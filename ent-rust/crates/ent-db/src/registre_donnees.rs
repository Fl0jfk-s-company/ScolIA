//! **Registre de classement des tables** (D-037, exigences E1, E9, E12 de
//! `docs/PRA_SAUVEGARDES.md` §18.4).
//!
//! Source unique, versionnée avec le code, qui classe **chaque** table de la
//! base : portée, colonne d'établissement, données personnelles, santé,
//! fichiers associés, export de portabilité, neutralisation à la restauration,
//! rétention. Il sert trois usages :
//!
//! 1. **garde-fou CI** : un test échoue si une table du schéma (après toutes les
//!    migrations) n'est pas classée, si une entrée ne correspond plus à une
//!    table, ou si une table « par établissement » n'a pas
//!    `etablissement_id NOT NULL` ni de RLS — sauf **exception explicite et
//!    motivée** (jamais masquée) ;
//! 2. **extraction d'un établissement / portabilité** (PRA §11, à venir) ;
//! 3. **neutralisation des files d'envoi à la restauration** (E9, F-014) :
//!    [`neutraliser_files_restauration`].
//!
//! Ajouter une table = ajouter une ligne ici (le test le rappelle). Ce n'est
//! pas de la mémoire de l'application : aucune donnée métier, que du catalogue.
//!
//! État des exceptions : chaque exception encore présente est une **dette
//! déclarée** ; le test échoue aussi si une exception devient inutile (table
//! corrigée), pour que la liste ne mente jamais.

use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Portée d'une table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Portee {
    /// Donnée d'un établissement : `etablissement_id NOT NULL` + RLS attendus.
    Etablissement,
    /// Référentiel commun à tous les établissements (jamais réécrit par une
    /// restauration d'établissement).
    ReferentielGlobal,
    /// Identité partagée entre établissements (D-013) : jamais de donnée métier.
    CompteMultiEtablissement,
    /// État technique ou de plateforme (sessions, verrous, racine des
    /// établissements…).
    Technique,
}

/// Fichiers associés à la table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fichiers {
    Aucun,
    /// Référence un document (objet) stocké ailleurs (`piece_document_id`, …).
    Reference,
    /// Porte une clé d'objet (`storage_key`) : fichier hors base.
    Objet,
    /// Contenu binaire **en base** (`BYTEA`) : à sortir (E5).
    Bytea,
    /// Fichier **hors base** (`storage_key` + empreinte) ; la colonne `BYTEA` historique existe
    /// encore mais n'est plus écrite par l'application : elle ne garde d'octets que pour les
    /// pièces non encore reprises (`reprise_bytea`). Disparaît avec l'étape 4 (suppression de la
    /// colonne) : la table passe alors en `Objet`.
    ObjetAvecResidu,
}

/// Rétention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retention {
    /// À définir (D-037 : durées de conservation à décider avec la direction / DPO).
    ADefinir,
    /// État éphémère : jamais restauré, jamais conservé.
    Ephemere,
    /// Durée minimale légale de conservation, en mois, **déclarée par défaut** par domaine
    /// (audit 2026-12-19, RG1). Déclaration seulement : aucune purge n'est programmée sur
    /// cette valeur ; la direction / le DPO peuvent la rallonger, jamais la raccourcir sous
    /// le minimum légal.
    DureeMois(u16),
}

/// Durée légale minimale par domaine (défaut sûr : ne jamais purger avant). Les autres
/// domaines restent `ADefinir` (D-037).
/// - comptabilité et finances : 10 ans (Code de commerce, art. L123-22) ;
/// - paie / RH : 5 ans (bulletins de paie, Code du travail, art. L3243-4 et D3243-5).
const fn retention_par_domaine(domaine: &str) -> Retention {
    match domaine.as_bytes() {
        b"comptabilite" | b"finances" => Retention::DureeMois(120),
        b"paie_rh" => Retention::DureeMois(60),
        _ => Retention::ADefinir,
    }
}

/// Nature d'une exception déclarée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    /// `etablissement_id` absent ou nullable sur une table « par établissement ».
    EtabNullable = 0,
    /// Pas de RLS sur une table « par établissement ».
    SansRls = 1,
    /// Aucune colonne d'horodatage (E6).
    SansHorodatage = 2,
}

/// Neutralisation à la restauration (E9) : ce qu'il faut faire d'une file ou
/// d'un effet de bord en attente sur une base restaurée. Le SQL est **fixe**
/// (littéraux de ce fichier) ; seul l'établissement éventuel est lié en paramètre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neutralisation {
    /// Rien à faire.
    Aucune,
    /// Vider la table (état de sécurité éphémère : sessions, défis, codes).
    Purge,
    /// `UPDATE table SET <set> WHERE <ou>` : suspend les éléments en attente,
    /// sans les supprimer (rejouables par un humain).
    Maj { set: &'static str, ou: &'static str },
    /// Classée « effet de bord » mais sans état à suspendre : la raison dit pourquoi.
    JournalSeul(&'static str),
    /// Ne modifie rien mais **compte** les lignes à revoir à la main (`ou`).
    Verification { ou: &'static str, pourquoi: &'static str },
}

/// Classement d'une table.
#[derive(Clone, Copy, Debug)]
pub struct ClasseTable {
    pub nom: &'static str,
    pub domaine: &'static str,
    pub portee: Portee,
    /// La table porte une colonne `etablissement_id`.
    pub colonne_etablissement: bool,
    pub donnees_personnelles: bool,
    pub sante: bool,
    pub fichiers: Fichiers,
    /// Incluse dans l'export de portabilité (RGPD art. 20) de la personne.
    pub export_portabilite: bool,
    /// Colonnes que l'export de la personne ne rend JAMAIS (motif écrit, demandeur… : elles révèlent un tiers ou une
    /// décision interne). Vide pour la plupart des tables ; l'assemblage de l'extrait les retire (lot G3).
    pub colonnes_hors_export: &'static [&'static str],
    /// Condition SQL (alias `x`) que doit remplir une ligne pour entrer dans l'export de la personne : ce qui n'est pas
    /// encore **publié** à la famille n'est jamais exporté (décision prise mais non publiée, suivi qui la révèle).
    /// L'assemblage de l'extrait (lot G3) l'applique ; vide pour la plupart des tables.
    pub export_si: Option<&'static str>,
    /// Raison écrite pour laquelle la table est exportable **sans** `export_si` ni `hors_export` (« tout exportable » :
    /// la famille ou l'élève a déjà reçu ou rédigé chaque ligne et chaque colonne). Exigée pour toute table `eva_*`
    /// exportée sans autre déclaration (test `toute_table_eva_exportee_est_declaree`).
    pub export_integral: Option<&'static str>,
    /// Table exportable pour la personne (art. 20) mais **absente de l'extrait par élève** : elle ne se rattache à aucun
    /// élève (registre de l'établissement, journal du personnel). Raison écrite exigée ; la base doit confirmer qu'elle
    /// n'a pas de colonne `eleve_id` (test `hors_export_par_eleve_est_justifie_et_sans_eleve`). L'assemblage de l'extrait
    /// (lot G3) saute ces tables ; aucune autre table exportée ne peut être sautée.
    pub hors_export_par_eleve: Option<&'static str>,
    pub neutralisation: Neutralisation,
    pub retention: Retention,
    exceptions: [Option<&'static str>; 3],
}

impl ClasseTable {
    /// Raison de l'exception de ce type, si elle est déclarée.
    pub fn exception(&self, e: Exception) -> Option<&'static str> {
        self.exceptions[e as usize]
    }

    /// Exceptions déclarées (type, raison).
    pub fn exceptions(&self) -> impl Iterator<Item = (Exception, &'static str)> + '_ {
        [Exception::EtabNullable, Exception::SansRls, Exception::SansHorodatage]
            .into_iter()
            .filter_map(|e| self.exception(e).map(|r| (e, r)))
    }

    /// La table est une file / un effet de bord à traiter à la restauration.
    pub fn est_file_envoi(&self) -> bool {
        !matches!(self.neutralisation, Neutralisation::Aucune)
    }
}

const fn t(nom: &'static str, domaine: &'static str, portee: Portee) -> ClasseTable {
    ClasseTable {
        nom,
        domaine,
        portee,
        colonne_etablissement: matches!(portee, Portee::Etablissement),
        donnees_personnelles: false,
        sante: false,
        fichiers: Fichiers::Aucun,
        export_portabilite: false,
        colonnes_hors_export: &[],
        export_si: None,
        export_integral: None,
        hors_export_par_eleve: None,
        neutralisation: Neutralisation::Aucune,
        retention: retention_par_domaine(domaine),
        exceptions: [None; 3],
    }
}

impl ClasseTable {
    const fn perso(mut self) -> Self {
        self.donnees_personnelles = true;
        self
    }
    const fn sante(mut self) -> Self {
        self.sante = true;
        self.donnees_personnelles = true;
        self
    }
    const fn fichiers(mut self, f: Fichiers) -> Self {
        self.fichiers = f;
        self
    }
    const fn export(mut self) -> Self {
        self.export_portabilite = true;
        self
    }
    /// Colonnes retirées de l'export de portabilité de la personne (voir [`ClasseTable::colonnes_hors_export`]).
    const fn hors_export(mut self, colonnes: &'static [&'static str]) -> Self {
        self.colonnes_hors_export = colonnes;
        self
    }
    /// Condition de ligne de l'export de portabilité (voir [`ClasseTable::export_si`]).
    const fn export_si(mut self, condition: &'static str) -> Self {
        self.export_si = Some(condition);
        self
    }
    /// « Tout exportable », avec la raison écrite (voir [`ClasseTable::export_integral`]).
    const fn tout_exportable(mut self, raison: &'static str) -> Self {
        self.export_integral = Some(raison);
        self
    }
    /// Hors de l'extrait par élève, avec la raison écrite (voir [`ClasseTable::hors_export_par_eleve`]).
    const fn hors_export_par_eleve(mut self, raison: &'static str) -> Self {
        self.hors_export_par_eleve = Some(raison);
        self
    }
    /// Table hors « par établissement » qui porte tout de même `etablissement_id`.
    const fn avec_etab(mut self) -> Self {
        self.colonne_etablissement = true;
        self
    }
    const fn neutralise(mut self, n: Neutralisation) -> Self {
        if matches!(n, Neutralisation::Purge) {
            self.retention = Retention::Ephemere;
        }
        self.neutralisation = n;
        self
    }
    const fn exc(mut self, e: Exception, raison: &'static str) -> Self {
        self.exceptions[e as usize] = Some(raison);
        self
    }
}

const N_PURGE: Neutralisation = Neutralisation::Purge;
/// Échéances de demandes (N1) : une base restaurée ne doit déclencher ni relance ni escalade ; elles sont
/// suspendues (jamais supprimées) et un humain les reprend (R-DM20 : une échéance suspendue ne court plus).
const N_DEM_ECHEANCE: Neutralisation = Neutralisation::Maj {
    set: "suspendue_depuis = now()",
    ou: "traitee_le IS NULL AND suspendue_depuis IS NULL",
};
/// Réservations de quota des espaces (socle 32, ET0) : les envois annoncés mais ni confirmés ni libérés sont libérés à la
/// restauration (le compteur d'occupation est ensuite recalculé depuis les versions et les réservations ouvertes).
const N_ESPACE_RESERVATION: Neutralisation = Neutralisation::Maj {
    set: "liberee_le = now(), liberee_motif = 'restauration'",
    ou: "confirmee_le IS NULL AND liberee_le IS NULL",
};
/// Brouillons d'action (socle 30, CH3a) : à la restauration, un brouillon `propose` passe `expire` et un brouillon `confirme` (exécution
/// interrompue) passe `echec` : ce sont les seules sorties que la garde de la table autorise depuis ces deux états.
const N_BROUILLON_OUVERT: Neutralisation = Neutralisation::Maj {
    set: "etat = CASE etat WHEN 'propose' THEN 'expire' ELSE 'echec' END",
    ou: "etat IN ('propose', 'confirme')",
};
const N_PUSH_DEVICE: Neutralisation = Neutralisation::Maj {
    set: "revoked_at = now(), revoque_motif = 'restauration'",
    ou: "revoked_at IS NULL",
};
const N_OUTBOX: Neutralisation = Neutralisation::Maj {
    set: "statut = 'echec', derniere_erreur = 'neutralise_restauration'",
    ou: "statut = 'a_distribuer'",
};
const N_NOTIF: Neutralisation = Neutralisation::Maj {
    set: "statut = 'ignore', motif = 'neutralise_restauration'",
    ou: "statut IN ('en_attente', 'envoi')",
};
const N_NTF_AVIS: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annule', annule_le = now(), annule_motif = 'neutralise_restauration'",
    ou: "statut IN ('prepare', 'planifie')",
};
const N_NTF_REMISE: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annulee', motif = 'neutralise_restauration'",
    ou: "statut IN ('planifiee', 'reservee')",
};
/// Envois aux prestataires (demandes, relances, bons de commande, avenants) encore en file : à ne
/// jamais laisser partir après une restauration (un bon de commande ne doit pas partir deux fois).
const N_ENVOI_PRESTATAIRE: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annule', derniere_erreur = 'neutralise_restauration'",
    ou: "statut = 'a_envoyer'",
};
/// Avis de restauration (commande, avenants) encore en file : à ne jamais laisser partir après une restauration.
const N_REPAS_AVIS: Neutralisation = Neutralisation::Maj {
    set: "statut = 'echec'",
    ou: "statut IN ('a_envoyer', 'sans_destinataire')",
};
/// Adresses de réponse à usage unique (D-065) : une base restaurée ne doit pas laisser vivre des clés émises
/// avant la restauration (elles pourraient viser un dossier qui n'est plus le même).
const N_REPONSE_CLE: Neutralisation = Neutralisation::Maj {
    set: "revoquee_le = now()",
    ou: "revoquee_le IS NULL",
};
const N_INSENVOI: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annule', derniere_erreur = 'neutralise_restauration'",
    ou: "statut = 'a_envoyer'",
};
/// Messages des rendez-vous d'inscription et des portes ouvertes : abandonnés et vidés à la restauration.
const N_ACCUEILENVOI: Neutralisation = Neutralisation::Maj {
    set: "statut = 'echec', corps = ''",
    ou: "statut = 'a_envoyer'",
};
const N_INSINV: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annulee'",
    ou: "statut IN ('a_envoyer', 'non_envoyee', 'envoyee')",
};
/// Invitation à un événement restée ouverte : close à la restauration, pour qu'une copie ne sollicite plus personne.
const N_EVTINV: Neutralisation = Neutralisation::Maj {
    set: "etat = 'close'",
    ou: "etat = 'ouverte'",
};
/// Lien personnel d'un invité : sans effet dans une base restaurée.
const N_INVLIEN: Neutralisation = Neutralisation::Maj {
    set: "lien_hash = NULL, lien_expire_le = NULL",
    ou: "lien_hash IS NOT NULL",
};
const N_AGINV: Neutralisation = Neutralisation::Maj {
    set: "annulee_le = now()",
    ou: "utilisee_le IS NULL AND annulee_le IS NULL",
};
const N_ELINV: Neutralisation = Neutralisation::Maj {
    set: "statut = 'revoquee'",
    ou: "statut = 'provisionne' AND activated_user_id IS NULL",
};
const N_COORD: Neutralisation = Neutralisation::Maj {
    set: "statut = 'annulee'",
    ou: "statut = 'envoye'",
};
/// Rappels de rendez-vous : `rappel_envoye_le IS NULL` déclenche un envoi ; une
/// base restaurée « oublierait » les rappels partis après la sauvegarde.
const N_RDV: Neutralisation = Neutralisation::Maj {
    set: "rappel_envoye_le = now()",
    ou: "statut = 'reserve' AND rappel_envoye_le IS NULL",
};
const N_PRENOT: Neutralisation = Neutralisation::Verification {
    ou: "date_execution >= current_date",
    pourquoi: "pré-notifications SEPA à échéance future : `envoyee_le` est posée à la génération, sans file d'envoi ; vérifier ce que les familles ont réellement reçu avant toute nouvelle génération",
};
const N_LOT: Neutralisation = Neutralisation::Verification {
    ou: "statut IN ('prepare', 'attente_seconde_validation', 'valide', 'remis')",
    pourquoi: "lots de prélèvements non exécutés : après une restauration, un lot « valide » ou « remis » peut avoir été remis à la banque avant la sauvegarde ; vérifier le portail bancaire, puis annuler le lot ou constater son exécution, jamais le remettre une seconde fois (double prélèvement, E9)",
};
const N_SEPA: Neutralisation = Neutralisation::Verification {
    ou: "statut IN ('prevu', 'exporte')",
    pourquoi: "prélèvements non exécutés : ne jamais exporter vers la banque sans revue humaine après une restauration (double prélèvement)",
};

/// Index des tâches du socle 29 : les tâches ouvertes sont closes « restauration » ; le rapprochement
/// les rouvre si la source les dit encore ouvertes (rien n'est jamais rejoué en silence).
const N_AFAIRE: Neutralisation = Neutralisation::Maj {
    set: "etat = 'sans_objet', issue = 'restauration', close_le = now()",
    ou: "etat IN ('ouverte', 'prise', 'en_attente')",
};

/// Le registre. Ordre alphabétique (aligné sur le catalogue).
pub const REGISTRE: &[ClasseTable] = &[
    // Socle 27, palier G3b + G4, lot 4 (migration 2546) : traces d'accès séparées du journal métier. `acc_trace` est
    // PARTITIONNÉE par mois : seule la table parent est classée, ses partitions (`acc_trace_AAAAMM`) lui sont rattachées
    // (le test « chaque partition est couverte par son parent » vérifie RLS, FORCE, politique et déclencheur sur
    // chacune). Neutralisation : aucune (rien à ré-émettre). `acc_purge` est le registre de plateforme des purges.
    t("acc_alerte", "conformite", Portee::Etablissement).perso(),
    t("acc_balayage", "conformite", Portee::Etablissement),
    t("acc_controle", "conformite", Portee::Etablissement).perso(),
    t("acc_differe", "conformite", Portee::Etablissement).perso(),
    t("acc_motif", "conformite", Portee::Etablissement),
    t("acc_nom_communique", "conformite", Portee::Etablissement).perso(),
    t("acc_purge", "conformite", Portee::Technique),
    t("acc_trace", "conformite", Portee::Etablissement).perso(),
    t("arc_versement", "conformite", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("arc_versement_objet", "conformite", Portee::Etablissement).perso(),
    t("brs_aide_attribution", "finances", Portee::Etablissement).perso().export(),
    t("brs_aide_dispositif", "finances", Portee::Etablissement),
    t("brs_bareme", "finances", Portee::Etablissement),
    t("brs_campagne", "finances", Portee::Etablissement),
    t("brs_dossier", "finances", Portee::Etablissement).perso().export(),
    t("brs_dossier_historique", "finances", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("états successifs d'un dossier de bourse, sans eleve_id : l'extrait d'un élève lit le dossier et son historique par le dossier, jamais cette table seule"),
    t("brs_echeance", "finances", Portee::Etablissement).perso().export(),
    t("brs_fonds", "finances", Portee::Etablissement),
    t("brs_fonds_consultation", "finances", Portee::Etablissement).perso(),
    t("brs_fonds_deliberation", "finances", Portee::Etablissement),
    t("brs_fonds_demande", "finances", Portee::Etablissement).perso().export(),
    t("brs_fonds_historique", "finances", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("états successifs d'une demande de fonds social, sans eleve_id : l'extrait d'un élève lit la demande et son historique par la demande, jamais cette table seule"),
    t("brs_fonds_membre", "finances", Portee::Etablissement).perso(),
    t("brs_piece", "finances", Portee::Etablissement).perso().export(),
    t("brs_prime", "finances", Portee::Etablissement).perso().export(),
    t("brs_quotient", "finances", Portee::Etablissement).perso().export(),
    t("brs_recours", "finances", Portee::Etablissement).perso().export(),
    t("brs_reglage_famille", "finances", Portee::Etablissement),
    t("brs_relance", "finances", Portee::Etablissement).perso().export(),
    t("cmp_attestation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("cmp_attestation_historique", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("cmp_attestation_type", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_correspondance", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_element", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_element_adapte_de", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_element_echelle", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_element_niveau", "evaluations_pedagogie", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (élément, niveau), figée avec la version publiée"),
    t("cmp_elements_travailles", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_elements_travailles_historique", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_parametre_annee", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_parametre_annee_journal", "evaluations_pedagogie", Portee::Etablissement),
    // Le motif d'un « non évaluable » est interne ; un positionnement d'évaluation ne sort qu'avec l'évaluation publiée.
    t("cmp_positionnement", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["motif_non_evaluable_code"])
        .export_si("x.evaluation_id IS NULL OR EXISTS (SELECT 1 FROM eva_evaluation e WHERE e.etablissement_id = x.etablissement_id AND e.id = x.evaluation_id AND e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee'))"),
    t("cmp_positionnement_historique", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("valeurs successives d'un positionnement, sans eleve_id : l'extrait d'un élève lit le positionnement et son historique par la fiche, jamais cette table seule"),
    t("cmp_projet", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_projet_cours", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_projet_eleve", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("cmp_referentiel", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_referentiel_journal", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_referentiel_version", "evaluations_pedagogie", Portee::Etablissement),
    t("cmp_synthese", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("cmp_synthese_historique", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("valeurs successives d'une synthèse de période, sans eleve_id : l'extrait d'un élève lit la synthèse par sa fiche, jamais cette table seule"),
    t("cns_avis_professeur", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_conseil", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_conseil_transition", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_delegation", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_delegues_sortie", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_examen", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_examen_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_examen_historique_mention", "evaluations_pedagogie", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne de détail de la version d'historique (ajout seul), datée par sa version"),
    t("cns_examen_mention", "evaluations_pedagogie", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne de détail de l'examen, datée par la version de l'examen (arrete_le) et par son historique"),
    t("cns_marquage", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_mention_type", "evaluations_pedagogie", Portee::Etablissement),
    t("cns_participant", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_pv", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("cns_reglage_alertes", "evaluations_pedagogie", Portee::Etablissement),
    t("cns_serie", "evaluations_pedagogie", Portee::Etablissement),
    t("cns_synthese_delegues", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Socle 27, G6a : gels, échéances, conservation intermédiaire, registre des exécutions (identifiants d'objets seulement).
    t("cons_echeance", "conformite", Portee::Etablissement).perso(),
    t("cons_effacement", "conformite", Portee::Etablissement).perso(),
    t("cons_effacement_rejoue", "conformite", Portee::Etablissement),
    t("cons_execution", "conformite", Portee::Etablissement),
    t("cons_fichier_a_retirer", "conformite", Portee::Etablissement).fichiers(Fichiers::Objet),
    t("cons_fin_contrat", "conformite", Portee::Etablissement).perso(),
    t("cons_fin_contrat_approbation", "conformite", Portee::Etablissement).perso(),
    t("cons_gel", "conformite", Portee::Etablissement).perso(),
    t("cons_gel_journal", "conformite", Portee::Etablissement).perso(),
    t("cons_intermediaire", "conformite", Portee::Etablissement).perso(),
    t("cons_journal_effacement", "conformite", Portee::Technique),
    t("cons_lot", "conformite", Portee::Etablissement).perso(),
    t("cons_lot_journal", "conformite", Portee::Etablissement).perso(),
    t("cons_lot_objet", "conformite", Portee::Etablissement).perso(),
    t("cons_lot_validation", "conformite", Portee::Etablissement).perso(),
    t("cons_piece", "conformite", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    // Socle 27, G1 : règles de conservation décidées par l'établissement ; le catalogue est dans le code.
    t("cons_reglage_sortie", "conformite", Portee::Etablissement).perso(),
    t("cons_regle", "conformite", Portee::Etablissement).perso(),
    t("cons_regle_journal", "conformite", Portee::Etablissement).perso(),
    t("cons_rejeu_etat", "conformite", Portee::Technique),
    t("cons_requisition", "conformite", Portee::Etablissement).perso(),
    t("cons_requisition_remise", "conformite", Portee::Etablissement).perso(),
    t("cons_sortie", "conformite", Portee::Etablissement).perso(),
    t("cons_visa", "conformite", Portee::Etablissement).perso(),
    t("eleve_acces_famille_ferme", "conformite", Portee::Etablissement).perso(),
    t("eleve_compte_suspendu", "conformite", Portee::Etablissement).perso(),
    t("eleve_diffusion_coupee", "conformite", Portee::Etablissement).perso(),
    t("ent_absence", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_absence_declaration", "assiduite", Portee::Etablissement).perso().sante().fichiers(Fichiers::Reference).export(),
    t("ent_absence_motif", "assiduite", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel statique (code, libellé), jamais modifié par un établissement"),
    t("ent_absence_motif_etab", "assiduite", Portee::Etablissement),
    t("ent_absence_rapprochement", "assiduite", Portee::Etablissement).perso().export(),
    // AR-03 (socle 15) : le motif d'une absence de personnel peut être médical ; la table sort du domaine
    // « assiduité » des élèves et porte la marque santé.
    t("ent_absence_rh", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absence_seance", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_absence_signal", "assiduite", Portee::Etablissement).perso().export(),
    // Socle 15 (absences des personnels, lots A0–A1) : la nature d'une absence est une donnée de santé
    // ou d'opinion (art. 9) ; seules ces tables la portent.
    t("ent_absp_absence", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_arret", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_avis_famille", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_circuit", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_circuit_regle", "personnels_absences", Portee::Etablissement),
    t("ent_absp_compteur_regle", "personnels_absences", Portee::Etablissement).export(),
    t("ent_absp_decision", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_decision_externe", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_demande_suppleance", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_dsn_suivi", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_element_paie", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_engagement_maintenu", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_etat", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_etat_ligne", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_gel", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_heure", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_heure_fait", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_impact", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_journal", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_message", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_mission_sortie", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_nature", "personnels_absences", Portee::Etablissement).exc(Exception::EtabNullable, "natures fournies par ScolIA (etablissement_id NULL autorisé, aucune donnée de personne), propres à l'établissement sinon"),
    t("ent_absp_nature_etab", "personnels_absences", Portee::Etablissement),
    t("ent_absp_param", "personnels_absences", Portee::Etablissement),
    t("ent_absp_piece", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_piece_lecture", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_plage", "personnels_absences", Portee::Etablissement).sante().export(),
    t("ent_absp_rattrapage", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_rattrapage_creneau", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_rcd_compte_rendu", "personnels_absences", Portee::Etablissement).export(),
    t("ent_absp_rcd_engagement", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_rcd_plan", "personnels_absences", Portee::Etablissement).export(),
    t("ent_absp_rcd_remontee", "personnels_absences", Portee::Etablissement).export(),
    t("ent_absp_rcd_remontee_ligne", "personnels_absences", Portee::Etablissement).export(),
    t("ent_absp_remplacement", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_reponse", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_absp_sollicitation", "personnels_absences", Portee::Etablissement).perso().export(),
    // Socle 18 (accords, autorisations, consentements) : catalogue de référence, objets, versions, décisions en ajout seul.
    t("ent_acc_campagne", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_catalogue", "dossier_eleve", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de référence fourni par ScolIA (R-FC6), évolue par migration, jamais modifié par un établissement"),
    t("ent_acc_catalogue_usage", "dossier_eleve", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "usages du catalogue de référence, statiques"),
    t("ent_acc_decision", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_decision_usage", "dossier_eleve", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille de la décision (clé composite) : datée par la décision, en ajout seul"),
    t("ent_acc_desaccord", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_document_lien", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_acc_incoherence", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_acc_journal", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_objet", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_objet_source", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_preuve", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_registre", "etablissement", Portee::Etablissement),
    // FO1 (R-FC72) : réglage de relecture (aucune donnée de personne).
    t("ent_acc_reglage", "etablissement", Portee::Etablissement),
    t("ent_acc_relance", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_rubrique", "etablissement", Portee::Etablissement),
    t("ent_acc_signature_demande", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_traduction", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_acc_usage", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_usage_declare", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_acc_version", "dossier_eleve", Portee::Etablissement),
    t("ent_acc_version_usage", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (version ↔ usage), datée par la version, figée à la publication"),
    t("ent_acces_secours", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_acces_temporaire", "personnels", Portee::Etablissement).perso().export(),
    t("ent_acces_temporaire_cours", "personnels", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par l'accès de visite"),
    t("ent_acces_temporaire_lecture", "personnels", Portee::Etablissement).perso().export(),
    t("ent_accueil_acces_refuse", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_acces_temporaire", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_alerte", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_alerte_pointage", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_alerte_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_compte_rendu", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_compte_rendu_action", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_danger", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_decision", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_exercice_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_lecture", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_livraison", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_mc_eleve", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_mc_entree", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_mc_qualification", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_mc_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_posture", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_ppms", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_ppms_fichier", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_ppms_lecture", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_ppms_publication", "vie_pratique", Portee::Etablissement),
    t("ent_accueil_public_envoi", "inscriptions", Portee::Etablissement).perso().neutralise(N_ACCUEILENVOI),
    t("ent_accueil_public_jeton", "inscriptions", Portee::Etablissement).perso(),
    t("ent_accueil_rapprochement", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_accueil_recherche", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_recherche_etape", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_remise", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_accueil_visite", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_acte_delai", "etablissement", Portee::Etablissement),
    t("ent_acte_rattachement", "etablissement", Portee::Etablissement),
    t("ent_adresse", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_adresse_protegee", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_aesh_affectation", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 29 (lot P2) : l'index des tâches est une PROJECTION reconstructible (§8.10, R-PO24) :
    // neutralisé à la restauration (les tâches ouvertes passent « sans objet / restauration »), puis
    // rebâti par le rapprochement, qui rouvre celles que leur propriétaire dit encore ouvertes.
    t("ent_afaire", "portails", Portee::Etablissement).perso().neutralise(N_AFAIRE),
    t("ent_afaire_cle", "portails", Portee::Etablissement),
    t("ent_afaire_destinataire", "portails", Portee::Etablissement).perso(),
    t("ent_afaire_etat_personnel", "portails", Portee::Etablissement).perso(),
    t("ent_afaire_journal", "portails", Portee::Etablissement).perso(),
    t("ent_afaire_nature_reglage", "portails", Portee::Etablissement),
    t("ent_afaire_prise", "portails", Portee::Etablissement).perso(),
    t("ent_affectation", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_affectation_supprimee", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 19, lot AG10 : abonnements iCal de l'agenda (empreinte du jeton seule).
    t("ent_agenda_abonnement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_audience", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_campagne", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_campagne_attente", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_agenda_campagne_creneau", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_campagne_hote", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_agenda_coupon", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_coupon_reponse", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_evenement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_journal", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_lieu_regle", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_occupe", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_participant", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_positionnement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_positionnement_fait", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_programme", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_programme_resp", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_rdv", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_rdv_fait", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_rdv_participant", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_rdv_proposition", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_agenda_rdv_suite", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_agenda_reservation", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_reservation_fait", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_seance_type", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_serie", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_serie_jour", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_session", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_session_creneau", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_session_inscription", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_session_lien", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_agenda_session_public", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agenda_session_voeu", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_agenda_type_local", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_agent", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_anniversaire", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_contact_urgence", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_depart", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_discipline", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_engagement", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_engagement_suspension", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_fonction", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_identifiant", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_installation", "personnels", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_agent_invitation", "personnels", Portee::Etablissement).perso().neutralise(N_AGINV),
    t("ent_agent_qualification", "personnels", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_agent_service_du", "personnels", Portee::Etablissement).perso().export(),
    t("ent_agent_service_du_composante", "personnels", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par le service dû"),
    t("ent_agent_voeu_service", "personnels", Portee::Etablissement).perso().export(),
    t("ent_alternance_calendrier", "structure_scolaire", Portee::Etablissement),
    t("ent_alternance_exception", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_alternance_exception_journal", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_alternance_jour", "structure_scolaire", Portee::Etablissement),
    t("ent_amenagement", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_annee_ouverture", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_annee_ouverture_eleve", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_annee_reouverture", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_annee_repartition_annonce", "personnels", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par la publication"),
    t("ent_annee_repartition_publication", "personnels", Portee::Etablissement).perso().export(),
    t("ent_annee_scolaire", "etablissement", Portee::Etablissement),
    t("ent_anniversaire_retrait", "personnels", Portee::Etablissement).perso().export(),
    t("ent_annonce", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_annuaire_tel", "personnels", Portee::Etablissement).perso().export(),
    t("ent_appareil_connu", "identite_acces", Portee::Technique).perso().export(),
    t("ent_appel", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_appel_delegation", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_appel_ligne", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_appel_ligne_histo", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_appel_operation", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_appel_refus", "assiduite", Portee::Etablissement).perso(),
    t("ent_appel_relance", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_accompagnement", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_alerte", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_attestation_employeur", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_certificat", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_contrat", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_contrat_fait", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_echange", "dossier_eleve", Portee::Etablissement),
    t("ent_apprentissage_echange_champ", "dossier_eleve", Portee::Etablissement),
    t("ent_apprentissage_entretien", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_export", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_export_evaluation", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_export_ligne", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_heures_distance", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_import", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_import_ligne", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_info_employeur", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_lien", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_lien_acces", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_livret_ligne", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_maintien", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_maitre", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_recap", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_recap_ligne", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_referent", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_reprise_ligne", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_reprise_lot", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_apprentissage_signature_titulaire", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_apprentissage_visite", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_arrivee_fait", "personnels", Portee::Etablissement).perso().export(),
    t("ent_arrivee_point", "personnels", Portee::Etablissement),
    t("ent_as_adhesion", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_as_autorisation", "periscolaire", Portee::Etablissement).perso(),
    t("ent_as_convocation", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_as_creneau", "periscolaire", Portee::Etablissement),
    t("ent_as_equipe", "periscolaire", Portee::Etablissement),
    t("ent_as_membre", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_as_reglage", "periscolaire", Portee::Etablissement),
    t("ent_as_rencontre", "periscolaire", Portee::Etablissement),
    t("ent_as_saison", "periscolaire", Portee::Etablissement),
    t("ent_asd_absence", "assiduite", Portee::Etablissement).perso().sante().export(),
    t("ent_asd_absence_declaration", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_absence_etat", "assiduite", Portee::Etablissement).perso().sante(),
    t("ent_asd_absence_seance", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_activite_appelee", "assiduite", Portee::Etablissement),
    t("ent_asd_alerte", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_alerte_suivi", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_appel_substitution", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_avis_demi_journee", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_compteur", "assiduite", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur par établissement et année scolaire (numéro du billet), pas d'horodatage"),
    t("ent_asd_contact", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_courrier", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_demande", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_demi_journee", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_dispense", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_dispense_version", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_dossier", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_dossier_evenement", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_export_trace", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_justificatif", "assiduite", Portee::Etablissement).perso().sante().fichiers(Fichiers::Objet).export(),
    t("ent_asd_justificatif_lecture", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_mois_arrete", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_mois_cloture", "assiduite", Portee::Etablissement),
    t("ent_asd_motif", "assiduite", Portee::Etablissement),
    t("ent_asd_motif_version", "assiduite", Portee::Etablissement),
    t("ent_asd_prevenir", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_proposition", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_rectification", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_regle", "assiduite", Portee::Etablissement),
    t("ent_asd_relance", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_relance_pause", "assiduite", Portee::Etablissement).perso().export()
        // Note interne sur la famille.
        .hors_export(&["motif"]),
    t("ent_asd_retard", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_retard_lot", "assiduite", Portee::Etablissement),
    t("ent_asd_signalement_transmission", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asd_situation", "assiduite", Portee::Etablissement).perso().sante().export(),
    t("ent_asd_situation_texte", "assiduite", Portee::Etablissement).perso().sante().export(),
    t("ent_asd_situation_version", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_tableau_pref", "assiduite", Portee::Etablissement).perso(),
    t("ent_asd_tableau_reglage", "assiduite", Portee::Etablissement),
    t("ent_asd_vigilance", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_asso_consentement", "etablissement", Portee::Etablissement).perso(),
    t("ent_asso_export", "etablissement", Portee::Etablissement),
    t("ent_asso_parents", "etablissement", Portee::Etablissement),
    t("ent_asso_representant", "etablissement", Portee::Etablissement).perso(),
    t("ent_astreinte_appel", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_astreinte_journal", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_astreinte_semaine", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_atelier_reglemente", "dossier_eleve", Portee::Etablissement),
    t("ent_attribution_cible", "personnels", Portee::Etablissement).perso().export(),
    t("ent_auto_gel", "conformite", Portee::Etablissement),
    // AU5 : gel des règles d'assiduité à la rentrée (réglage, aucune donnée de personne).
    t("ent_auto_gel_rentree", "etablissement", Portee::Etablissement),
    t("ent_auto_reglage", "conformite", Portee::Etablissement),
    t("ent_auto_reglage_param", "conformite", Portee::Etablissement),
    t("ent_auto_regle", "conformite", Portee::Etablissement),
    t("ent_auto_regle_bilan", "conformite", Portee::Etablissement),
    t("ent_auto_regle_condition", "conformite", Portee::Etablissement),
    t("ent_auto_regle_effet", "conformite", Portee::Etablissement),
    t("ent_auto_regle_exclusion", "conformite", Portee::Etablissement).perso(),
    t("ent_auto_regle_execution", "conformite", Portee::Etablissement).perso(),
    t("ent_auto_regle_execution_effet", "conformite", Portee::Etablissement).perso(),
    t("ent_auto_regle_execution_fait", "conformite", Portee::Etablissement).perso(),
    t("ent_auto_regle_retour", "conformite", Portee::Etablissement).perso(),
    t("ent_auto_regle_version", "conformite", Portee::Etablissement),
    t("ent_bank_rapprochement", "finances", Portee::Etablissement).perso().export(),
    t("ent_bat_controle", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_bat_passage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_bat_piece", "vie_pratique", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_bat_reserve", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_batiment", "etablissement", Portee::Etablissement),
    t("ent_bilan_cycle", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_bilan_cycle_avis", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_bilan_cycle_composante", "evaluations_pedagogie", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille : datée par ent_bilan_cycle"),
    t("ent_bilan_cycle_connaissance", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_bilan_cycle_demande", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_bilan_cycle_version", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_bourse_type", "finances", Portee::Etablissement),
    // Socle 30 (assistant IA), lot CH3a (2602) : brouillons d'action (assistant, palette, règles, contrôles). Les brouillons ouverts sont
    // expirés à la restauration (E9) : une base restaurée ne doit jamais laisser confirmer une action préparée avant la panne.
    t("ent_brouillon_action", "conformite", Portee::Etablissement).perso().neutralise(N_BROUILLON_OUVERT),
    t("ent_brouillon_element", "conformite", Portee::Etablissement).perso(),
    t("ent_brouillon_evenement", "conformite", Portee::Etablissement).perso(),
    t("ent_brouillon_parametre", "conformite", Portee::Etablissement).perso(),
    t("ent_bts_attestation", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_bts_attestation_ligne", "dossier_eleve", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne figée de l'attestation (ajout seul), datée par ent_bts_attestation (delivree_le)"),
    t("ent_bts_benefice", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_bts_candidat", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_bts_ccf_lien", "structure_scolaire", Portee::Etablissement),
    t("ent_bts_classe", "structure_scolaire", Portee::Etablissement),
    t("ent_bts_credit", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_bts_epreuve", "structure_scolaire", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille d'une version de référentiel, datée par ent_bts_referentiel et figée à sa publication"),
    t("ent_bts_exa_epreuve", "structure_scolaire", Portee::Etablissement),
    t("ent_bts_habilitation", "structure_scolaire", Portee::Etablissement),
    t("ent_bts_mode", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_bts_referentiel", "structure_scolaire", Portee::Etablissement),
    t("ent_bts_stage_exigence", "structure_scolaire", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille d'une version de référentiel, datée par ent_bts_referentiel et figée à sa publication"),
    t("ent_bul_demande", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_bul_reglage", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_bul_reglage_classe", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_bul_reglage_matiere", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_bulletin", "evaluations_pedagogie", Portee::Etablissement).perso().fichiers(Fichiers::Objet).export()
        // Un bulletin jamais publié n'a pas été remis à la famille (un bulletin remplacé après publication, si).
        .export_si("x.publie_le IS NOT NULL"),
    t("ent_bureautique_reglage", "espaces", Portee::Etablissement),
    t("ent_cahier_texte", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_calendrier_cible", "emploi_du_temps_structure", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (calendrier ↔ cible), datée par le calendrier"),
    t("ent_calendrier_evenement", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_campagne", "communication_technique", Portee::Etablissement).neutralise(Neutralisation::JournalSeul("une campagne lancée a déjà créé ses envois dans ent_notification_envoi (neutralisés)")),
    t("ent_campagne_destinataire", "communication_technique", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par la campagne"),
    t("ent_carnet_entree", "vie_scolaire", Portee::Etablissement).perso().export(),
    t("ent_carte_retrait", "vie_pratique", Portee::Etablissement)
        .perso()
        .export()
        .hors_export(&["empreinte"]),
    t("ent_casier_distribution", "espaces", Portee::Etablissement).perso().export(),
    t("ent_casier_remise", "espaces", Portee::Etablissement).perso().export(),
    t("ent_catalogue_indicateur", "dossier_eleve", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue du logiciel (pastilles de l'élève), égal à `domain_eleve::CATALOGUE_INDICATEURS`, évolue par migration, jamais modifié par un établissement"),
    t("ent_cdi_abonnement", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_autorite", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_avis", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_avis_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_avis_trace", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_bareme", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_commande", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_commande_ligne", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_compteur", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_consultation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_creneau", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_demande", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_demande_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_fermeture", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_liste", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_liste_notice", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_localisation", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_lot_import", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_lot_import_element", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_notice", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_notice_auteur", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_notice_sujet", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_numero", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_parametres", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_perte", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_portail_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_projet", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_projet_inscrit", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_reception", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_recolement", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_recolement_scan", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_reglement", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_responsable", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_ressource", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_selection", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_selection_notice", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_serie", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_suggestion", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdi_sujet", "vie_pratique", Portee::Etablissement),
    t("ent_cdi_venue", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_cdt_abonnement", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_acces_inspection", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_acces_inspection_cours", "cahier_textes", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par l'accès d'inspection"),
    t("ent_cdt_acces_inspection_historique", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_affichage", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_alerte_charge", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_amenagement_leve", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_amenagement_simule", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_archive", "cahier_textes", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_cdt_choix", "cahier_textes", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("corrigé du professeur (bon choix, appariement) : sans eleve_id, jamais dans l'extrait d'un élève, il ne sort qu'à l'heure de correction (R-C31)"),
    t("ent_cdt_cloture", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_coche", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_consentement_exemple", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_consultation", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_continuite", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_continuite_cours", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_continuite_refus", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_contribution", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_contribution_version", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_copies_decision", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_delai_demande", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_depot", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_depot_signalement", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_echeance_eleve", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_entree", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_entree_notion", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_entree_version", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_exercice", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_exercice_correction", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_export", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_groupe", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_groupe_membre", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_historique", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_cdt_lien", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_nature", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_note_accompagnement", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_observation", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_observation_reponse", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_panne", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_piece", "evaluations_pedagogie", Portee::Etablissement).perso().fichiers(Fichiers::Objet).export(),
    t("ent_cdt_piece_jointe", "cahier_textes", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_cdt_progression", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_progression_etape", "cahier_textes", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par la progression"),
    t("ent_cdt_progression_partage", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_quarantaine", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_question", "cahier_textes", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("énoncés et explications du professeur : sans eleve_id, jamais dans l'extrait d'un élève, l'explication ne sort qu'à l'heure de correction (R-C31)"),
    t("ent_cdt_reglage", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_reglage_format", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_relance", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_remise", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_reponse_attendue", "cahier_textes", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("réponses acceptées du corrigé : sans eleve_id, jamais dans l'extrait d'un élève, elles ne sortent qu'à l'heure de correction (R-C31)"),
    t("ent_cdt_report", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_resume_envoi", "cahier_textes", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("trace des résumés hebdomadaires déjà envoyés (déduplication) ; l'envoi passe par ent_outbox / ent_notification_envoi (neutralisés)")),
    t("ent_cdt_retour", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_retour_critere", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_retour_version", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_signalement_copie", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_statut", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_tentative", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_tentative_element", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_tentative_reponse", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_travail", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_travail_cible", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_travail_exercice", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_cdt_travail_format", "cahier_textes", Portee::Etablissement),
    t("ent_cdt_travail_version", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_variante", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_variante_eleve", "cahier_textes", Portee::Etablissement).perso().export(),
    t("ent_cdt_visa", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_cdt_visa_element", "cahier_textes", Portee::Etablissement),
    t("ent_cfa_cg_tiers", "comptabilite", Portee::Etablissement),
    t("ent_cfa_partenaire", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_cfa_reclamation", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cg_achat_parametre", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_achat_relance_parametre", "comptabilite", Portee::Etablissement),
    t("ent_cg_affectation", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_agent_tiers", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_amortissement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_ancre_fournisseur", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_annexe_texte", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_arrete", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_avis_paiement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_axe", "comptabilite", Portee::Etablissement),
    t("ent_cg_balance_cabinet", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_balance_cabinet_justification", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_balance_cabinet_ligne", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_balance_n1", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_budget", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_budget_ligne", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_caisse", "comptabilite", Portee::Etablissement),
    t("ent_cg_caisse_comptage", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_caisse_operation", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_catalogue_article", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_categorie_achat", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_cle_part", "comptabilite", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne d'une clé de répartition : l'horodatage est porté par `ent_cg_cle_repartition`"),
    t("ent_cg_cle_repartition", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_colis", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_collision_levee", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_commande", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_commande_demande", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_commande`"),
    t("ent_cg_commande_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_commande`"),
    t("ent_cg_compte", "comptabilite", Portee::Etablissement),
    t("ent_cg_compte_bancaire", "comptabilite", Portee::Etablissement),
    t("ent_cg_compteur", "comptabilite", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur technique (numérotation), valeur seule"),
    t("ent_cg_contrat", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_contrat_echeance", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_contrat`"),
    t("ent_cg_courriel_piece", "comptabilite", Portee::Etablissement).perso().export(),
    t("ent_cg_courriel_recu", "comptabilite", Portee::Etablissement).perso().export(),
    t("ent_cg_declaration_interet", "comptabilite", Portee::Etablissement).perso().export(),
    t("ent_cg_demande", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_contributeur", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_devis", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_enveloppe", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "rattachement : l'horodatage est porté par `ent_cg_demande`"),
    t("ent_cg_demande_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_demande`"),
    t("ent_cg_demande_occurrence", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_recurrente", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_recurrente_ligne", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_relance", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_demande_validation", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_denree_prix", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_denree_produit", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_dossier_procedures", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_ecriture", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_ecriture_analytique", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_ecriture_ligne", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_engagement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_engagement_mouvement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_entite", "comptabilite", Portee::Etablissement),
    t("ent_cg_enveloppe", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_enveloppe_credit", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_enveloppe_depassement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_enveloppe_membre", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "membre d'une enveloppe : l'horodatage est porté par `ent_cg_enveloppe`"),
    t("ent_cg_envoi_ddfip", "comptabilite", Portee::Etablissement).neutralise(Neutralisation::JournalSeul("date notée du compte de résultat envoyé par l'organisme gestionnaire : l'ENT n'envoie rien")),
    t("ent_cg_etat_annuel", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_etat_annuel_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'un état : l'horodatage est porté par `ent_cg_etat_annuel`"),
    t("ent_cg_etat_rapprochement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_exercice", "comptabilite", Portee::Etablissement),
    t("ent_cg_facture_decision", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_facture_fournisseur", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_facture_fournisseur_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_facture_fournisseur`"),
    t("ent_cg_fec", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fonds_dedie", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fournisseur", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fournisseur_banque", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fournisseur_contact", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fournisseur_fusion", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_fournisseur_vigilance", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_geste", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_iban_attestation", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_immobilisation", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_inventaire", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_journal", "comptabilite", Portee::Etablissement),
    t("ent_cg_lecture_champ", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_lecture_controle", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_lecture_validee", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_lettrage", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_lettrage_ligne", "comptabilite", Portee::Etablissement).exc(Exception::SansHorodatage, "liaison lot ↔ ligne d'écriture en ajout seul : la date est celle du lot (`ent_cg_lettrage.lettre_le`)").export(),
    t("ent_cg_litige", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_litige_echange", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_livre_inventaire", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_lot_paiement", "comptabilite", Portee::Etablissement).export().neutralise(Neutralisation::Maj {
        set: "etat = 'annule', annule_motif = 'neutralisé à la restauration', annule_le = now(), neutralise = true",
        ou: "etat IN ('valide', 'genere')",
    }),
    t("ent_cg_lot_paiement_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'un lot : l'horodatage est porté par `ent_cg_lot_paiement`"),
    t("ent_cg_montant_devise", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_mouvement_bancaire", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_note_frais", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_note_frais_bareme", "comptabilite", Portee::Etablissement),
    t("ent_cg_note_frais_decision", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_note_frais_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_note_frais`"),
    t("ent_cg_note_frais_parametre", "comptabilite", Portee::Etablissement),
    t("ent_cg_note_frais_reglement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_note_version", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_paiement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_paiement_reglage", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_parametre", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_periode", "comptabilite", Portee::Etablissement),
    t("ent_cg_piece_entrante", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_piece_structure", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_piece_texte", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_post_arrete", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_prevision", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_rapprochement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_rapprochement_bancaire", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_reception", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_reception_expediteur", "comptabilite", Portee::Etablissement).perso().export(),
    t("ent_cg_reception_ligne", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne figée d'une pièce : l'horodatage est porté par `ent_cg_reception`"),
    t("ent_cg_reception_reglage", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_regie", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_regie_depense", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_regie_mouvement", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_regime_fonction", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_regle_analytique", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_releve", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_revision_compte", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_revision_visa", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_revue_mensuelle", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_sceau", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_sceau_tete", "comptabilite", Portee::Etablissement).export().exc(Exception::SansHorodatage, "tête de chaîne figée d'un sceau : l'horodatage est porté par `ent_cg_sceau`"),
    t("ent_cg_schema", "comptabilite", Portee::Etablissement),
    t("ent_cg_schema_ligne", "comptabilite", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne de schéma figée, en ajout seul avec la version"),
    t("ent_cg_section", "comptabilite", Portee::Etablissement),
    t("ent_cg_subvention", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_subvention_reprise", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_suppleant", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_tiers", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_unite_oeuvre", "comptabilite", Portee::Etablissement).export(),
    t("ent_cg_virement_emetteur", "comptabilite", Portee::Etablissement).export(),
    t("ent_classe", "structure_scolaire", Portee::Etablissement),
    t("ent_code_secours", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE),
    t("ent_col_conv", "messagerie", Portee::Etablissement).perso(),
    t("ent_col_membre", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_col_msg", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_col_msg_version", "messagerie", Portee::Etablissement).perso(),
    t("ent_col_piece", "messagerie", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_col_reglage", "messagerie", Portee::Etablissement),
    t("ent_competence_evaluation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_competence_evaluation_journal", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_competence_item", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_compte_inactivite", "identite_acces", Portee::Technique).perso(),
    t("ent_conflit_interet", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_conseil_classe", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_conseil_classe_dossier", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        // Comme le bulletin : rien du conseil avant sa publication à la famille.
        .export_si("(x.visible_famille AND x.decided_at IS NOT NULL) OR EXISTS (SELECT 1 FROM ent_conseil_classe c JOIN ent_bulletin b ON b.etablissement_id = c.etablissement_id AND b.periode_id = c.periode_id WHERE c.etablissement_id = x.etablissement_id AND c.id = x.conseil_id AND c.statut = 'tenu' AND b.eleve_id = x.eleve_id AND b.publie_le IS NOT NULL)"),
    t("ent_conseil_classe_dossier_journal", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        // Comme le bulletin : rien du conseil avant sa publication à la famille.
        .export_si("EXISTS (SELECT 1 FROM ent_conseil_classe c JOIN ent_bulletin b ON b.etablissement_id = c.etablissement_id AND b.periode_id = c.periode_id WHERE c.etablissement_id = x.etablissement_id AND c.id = x.conseil_id AND c.statut = 'tenu' AND b.eleve_id = x.eleve_id AND b.publie_le IS NOT NULL)"),
    // Socle 33, continuité pédagogique (7600, 7601, 7603).
    t("ent_continuite_activation", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_activation_perimetre", "messagerie", Portee::Etablissement),
    t("ent_continuite_bilan", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_cellule", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_contact", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_demi_groupe_eleve", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_journal", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_plan", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_prioritaire", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_sans_equipement", "messagerie", Portee::Etablissement).perso(),
    t("ent_continuite_scenario", "messagerie", Portee::Etablissement),
    t("ent_continuite_scenario_niveau", "messagerie", Portee::Etablissement),
    t("ent_continuite_section", "messagerie", Portee::Etablissement),
    t("ent_contrainte_publiee", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_controle_anomalie", "conformite", Portee::Etablissement).perso(),
    t("ent_controle_reglage", "conformite", Portee::Etablissement),
    t("ent_convention_stage", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_coord_reprise_marque", "dossier_personnes", Portee::Technique),
    t("ent_coordonnee_verification", "dossier_personnes", Portee::Etablissement).perso().neutralise(N_COORD),
    t("ent_courrier_entrant", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_courrier_piece", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_courrier_reglage", "documents", Portee::Etablissement),
    t("ent_cours", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_cours_a_traiter", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_cours_alignement", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_cours_alignement_membre", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_cours_membre", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_covoit_annonce", "transports", Portee::Etablissement).perso().export(),
    t("ent_covoit_contact", "transports", Portee::Etablissement).perso().export(),
    t("ent_cpge_attestation", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_cpge_colle", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_colle_evaluation", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_colle_heure", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_cpge_colle_note", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cpge_colloscope", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_concours", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_cpge_convention_universite", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_credit_annuel", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cpge_inscription_journal", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cpge_inscription_parallele", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cpge_transmission", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_transmission_ligne", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_cpge_trinome", "structure_scolaire", Portee::Etablissement),
    t("ent_cpge_trinome_membre", "dossier_eleve", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "période datée (du, au) : l'appartenance au trinôme porte ses propres dates"),
    t("ent_creneau_rdv", "emploi_du_temps_structure", Portee::Etablissement).perso().neutralise(N_RDV),
    t("ent_delegation", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_delegation_droit", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_delegation_droit_cible", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_delegue_message", "etablissement", Portee::Etablissement).perso(),
    t("ent_deliberation", "etablissement", Portee::Etablissement).perso(),
    t("ent_deliberation_compteur", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur technique de numérotation par exercice, sans histoire propre"),
    t("ent_dem_abonne", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_consultation", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_consultation_partage", "demandes", Portee::Etablissement),
    t("ent_dem_demande", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_echeance", "demandes", Portee::Etablissement).neutralise(N_DEM_ECHEANCE),
    t("ent_dem_fait", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_fichier", "demandes", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_dem_file", "demandes", Portee::Etablissement),
    t("ent_dem_file_membre_regle", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_file_palier", "demandes", Portee::Etablissement),
    t("ent_dem_guichet", "demandes", Portee::Etablissement),
    t("ent_dem_guichet_journal", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_hse", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_hse_decision", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_hse_enveloppe", "demandes", Portee::Etablissement),
    t("ent_dem_hse_enveloppe_mvt", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_hse_export", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_hse_public", "demandes", Portee::Etablissement),
    t("ent_dem_hse_reglage", "demandes", Portee::Etablissement),
    t("ent_dem_hse_seance", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_lien", "demandes", Portee::Etablissement),
    t("ent_dem_message", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_nature_etab", "demandes", Portee::Etablissement),
    t("ent_dem_nature_public", "demandes", Portee::Etablissement),
    t("ent_dem_numerotation", "demandes", Portee::Etablissement),
    t("ent_dem_personne_visee", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_piece", "demandes", Portee::Etablissement).perso().export().fichiers(Fichiers::Reference),
    t("ent_dem_reglage_journal", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_repli_rh", "demandes", Portee::Etablissement),
    t("ent_dem_reponse_type", "demandes", Portee::Etablissement),
    // Reprise du Next.js (N1-5) : classée « reprise », purgeable après la décision de Florian (E8, migration 3059).
    t("ent_dem_reprise_correspondance", "demandes", Portee::Etablissement),
    t("ent_dem_reprise_demandeur", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_reprise_lot", "demandes", Portee::Etablissement),
    t("ent_dem_reprise_proposition", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_repro", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_repro_cible", "demandes", Portee::Etablissement),
    t("ent_dem_repro_document", "demandes", Portee::Etablissement).perso().export().fichiers(Fichiers::Reference),
    t("ent_dem_repro_fichier", "demandes", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_dem_repro_lieu_retrait", "demandes", Portee::Etablissement),
    t("ent_dem_repro_oeuvre", "demandes", Portee::Etablissement),
    t("ent_dem_repro_receptionnaire", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_repro_recurrence", "demandes", Portee::Etablissement).perso(),
    t("ent_dem_repro_site_reglage", "demandes", Portee::Etablissement),
    t("ent_dem_routage_regle", "demandes", Portee::Etablissement),
    t("ent_dem_sst_fiche", "demandes", Portee::Etablissement).perso().export(),
    t("ent_dem_sst_reglage", "demandes", Portee::Etablissement),
    t("ent_dem_valeur", "demandes", Portee::Etablissement).perso().export(),
    t("ent_demande_structure", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_depart", "dossier_eleve", Portee::Etablissement).perso().export().hors_export(&["motif", "ecarte_motif", "motif_annonce", "motif_sans_accord", "cree_par", "traite_par"]),
    t("ent_depart_ligne", "dossier_eleve", Portee::Etablissement).perso().export().hors_export(&["motif", "maj_par"]),
    t("ent_depart_transmission", "inscriptions", Portee::Etablissement).perso(),
    // Contre-revue du pilote (passe 6, M-B) : archive des devoirs de l'ancienne grille (classe, titre, date, auteur) : SANS
    // `eleve_id`, elle couvre tous les devoirs de l'établissement, publiés ou non. L'exporter livrerait à un élève les devoirs
    // des autres classes et des devoirs jamais publiés : hors export. Le devoir d'une note publiée est déjà rendu par
    // `ent_note_archive` (son libellé) et par l'évaluation reprise (`eva_evaluation`).
    t("ent_derogation_travaux", "dossier_eleve", Portee::Etablissement),
    t("ent_derogation_travaux_code", "dossier_eleve", Portee::Etablissement),
    t("ent_devoir_archive", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Socle 13, lot D1 (2262, 2263) : brique discipline. Le journal et les compteurs ne portent aucun texte ; les faits,
    // observations, rôles et textes famille sont des données personnelles d'élèves (C2). Leur export de portabilité
    // (la seule implication de l'élève, jamais les faits internes d'un incident qui en cite d'autres) attend l'avis du
    // DPO (§30.4) : hors export d'ici là.
    t("ent_dis_accueil_exclusion", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_alerte", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_alerte_fait", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_alternative", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_archive_texte", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_audition", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_bordereau", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_categorie_fait", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_choix_parents_majeur", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_commission_cas", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_commission_membre", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_commission_seance", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_compteur", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_compteur_educatif", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_confiscation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_conseil_vote", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_contestation_faits", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_defense", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_demande_effacement", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_demande_saisine", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_effacement", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_eleve_suivi_adulte", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_eloignement", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_etat_attendu", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_exclusion_cours", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_fin_scolarite", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_gel", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_implique", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_incident", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_incident_categorie", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_incident_piece", "vie_scolaire", Portee::Etablissement).perso().fichiers(Fichiers::Reference),
    t("ent_dis_instance_membre", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_journal", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_mesure", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_mesure_conservatoire", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_mesure_type", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_observation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_piece", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_piece_emise", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_piece_occultee", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_procedure", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_procedure_demande", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_procedure_destinataire", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_procedure_incident", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_profil", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_punition", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_punition_contestation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_punition_type", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_rapport_demande", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_recours", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_remise_eleve", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_responsabilisation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_responsabilisation_heure", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_retenue_affectation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_retenue_gabarit", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_retenue_seance", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_sanction", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_sanction_jour", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_seance", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_seance_procedure", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_seance_siege", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_signalement", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_signalement_externe", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_etape", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_lien", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_mesure", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_personne", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_referent", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_situation_transmission", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_structure", "vie_scolaire", Portee::Etablissement),
    t("ent_dis_suite", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_suivi", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_suivi_entree", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_suivi_membre", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_sursis_revocation", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_suspension_acces", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_texte_famille", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_dis_vigilance_regle", "vie_scolaire", Portee::Etablissement),
    t("ent_dispense_vs", "assiduite", Portee::Etablissement).perso().sante().export(),
    t("ent_disponibilite", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_doc_a_signer", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_doc_acces_beneficiaire", "documents", Portee::Etablissement).perso().export()
        .exc(Exception::SansHorodatage, "table de liaison (accès, personne), datée par l'accès temporaire"),
    t("ent_doc_acces_document", "documents", Portee::Etablissement)
        .exc(Exception::SansHorodatage, "table de liaison (accès, document), datée par l'accès temporaire"),
    t("ent_doc_acces_temporaire", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_circuit", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_compteur", "documents", Portee::Etablissement),
    t("ent_doc_consultation", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_courrier", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_courrier_compteur", "documents", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur de rang (une ligne par sens et année), la date de chaque numéro est celle du courrier"),
    t("ent_doc_courrier_suivi", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_defi", "documents", Portee::Etablissement).perso(),
    t("ent_doc_document", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_elimination_reglage", "documents", Portee::Etablissement),
    t("ent_doc_entite", "documents", Portee::Etablissement),
    t("ent_doc_entite_famille", "documents", Portee::Etablissement),
    t("ent_doc_entite_identifiant", "documents", Portee::Etablissement),
    t("ent_doc_exemplaire", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_horodatage", "documents", Portee::Etablissement),
    t("ent_doc_horodatage_nature", "documents", Portee::Etablissement),
    t("ent_doc_horodatage_service", "documents", Portee::Etablissement),
    t("ent_doc_identite", "documents", Portee::Etablissement),
    t("ent_doc_journal", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_lot", "documents", Portee::Etablissement),
    t("ent_doc_lot_element", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_mise_a_disposition", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_nature_param", "documents", Portee::Etablissement),
    t("ent_doc_nature_texte", "documents", Portee::Etablissement),
    t("ent_doc_piece", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_piece_decision", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_piece_demande", "documents", Portee::Etablissement).perso().export(),
    t("ent_doc_signataire", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_signataire_mode", "documents", Portee::Etablissement),
    t("ent_doc_signature", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_signature_menu", "documents", Portee::Etablissement),
    t("ent_doc_version", "documents", Portee::Etablissement).perso().export().fichiers(Fichiers::Objet),
    t("ent_doc_version_donnee", "documents", Portee::Etablissement).perso().export(),
    t("ent_document_grant", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_dossier_proposition", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_dotation", "structure_scolaire", Portee::Etablissement),
    t("ent_dsn_anomalie", "paie_rh", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille de la déclaration DSN (ajout seul sauf motivation), datée par sa déclaration"),
    t("ent_dsn_code", "paie_rh", Portee::Etablissement),
    t("ent_dsn_declaration", "paie_rh", Portee::Etablissement),
    t("ent_dsn_employeur", "paie_rh", Portee::Etablissement),
    t("ent_dsn_fichier", "paie_rh", Portee::Etablissement).perso(),
    t("ent_dsn_retour", "paie_rh", Portee::Etablissement),
    t("ent_dsn_salarie", "paie_rh", Portee::Etablissement).perso(),
    t("ent_dsn_telechargement", "paie_rh", Portee::Etablissement),
    // Socle 9, lot X1b : moteur d'échanges (paramétrage, réception, lots, enregistrements, rejets) ; aucune valeur personnelle
    // (clés de la source, compteurs, codes). Le fichier brut vit dans le socle 7.
    t("ent_ech_canal", "echanges", Portee::Etablissement),
    t("ent_ech_connecteur_etab", "echanges", Portee::Etablissement),
    t("ent_ech_correspondance", "echanges", Portee::Etablissement),
    t("ent_ech_disparu", "echanges", Portee::Etablissement).perso().export(),
    t("ent_ech_enregistrement", "echanges", Portee::Etablissement),
    t("ent_ech_export", "echanges", Portee::Etablissement),
    t("ent_ech_export_personne", "echanges", Portee::Etablissement).perso(),
    t("ent_ech_lot", "echanges", Portee::Etablissement),
    t("ent_ech_lot_etape", "echanges", Portee::Etablissement),
    t("ent_ech_memoire", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_ech_profil", "echanges", Portee::Etablissement),
    t("ent_ech_profil_degre", "echanges", Portee::Etablissement),
    t("ent_ech_reception", "echanges", Portee::Etablissement).fichiers(Fichiers::Reference),
    t("ent_ech_rejet", "echanges", Portee::Etablissement),
    t("ent_ech_valeur_source", "echanges", Portee::Etablissement),
    t("ent_ecole_appel", "vie_scolaire", Portee::Etablissement),
    t("ent_ecole_appel_journal", "vie_scolaire", Portee::Etablissement),
    t("ent_ecole_appel_ligne", "vie_scolaire", Portee::Etablissement).perso().export(),
    t("ent_ecole_cahier_entree", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_cahier_journal", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_classe_equipe", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_ecole_classe_niveau", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_commune_convention", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_commune_liste", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_eleve_niveau", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_ecole_livret_periode", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ecole_livret_position", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ecole_onde_export", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_photo", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_ecole_photo_eleve", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_ecole_profil", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_ecole_rythme", "emploi_du_temps_structure", Portee::Etablissement),
    // Socle 10, lot T9 : abonnements iCal (empreinte du jeton seule).
    t("ent_edt_abonnement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 10, lot T4 : accusé d'un changement, liens des écrans de hall (l'empreinte du jeton ne s'exporte pas).
    t("ent_edt_accuse", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_affichage_jeton", "emploi_du_temps_structure", Portee::Etablissement).perso().export().hors_export(&["empreinte"]),
    t("ent_edt_annulation_masse", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_besoin", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_calcul_reglage", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_calendrier_ab", "emploi_du_temps_structure", Portee::Etablissement),
    // Socle 10, lot T14 : ateliers à inscription (campagnes, public, ateliers ; vœux et affectations des élèves).
    t("ent_edt_choix", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_choix_affectation", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_choix_campagne", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_choix_public", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_choix_session", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_contrainte", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_contrainte_etab", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_creneau", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 10, lot T13 : demandes des professeurs, leur journal (ajout seul) et l'interrupteur d'auto-acceptation (S-80).
    t("ent_edt_demande", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_demande_journal", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_demande_reglage", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_deplacement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Archive datée des déplacements levés (A0, AR-15) : rien ne s'efface.
    t("ent_edt_deplacement_leve", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_exception", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Archive datée des exceptions levées ou remplacées (A0, AR-15) : rien ne s'efface.
    t("ent_edt_exception_levee", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_generation", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_generation_manque", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_import", "emploi_du_temps_structure", Portee::Etablissement),
    // Socle 10, lot T5 : version individuelle d'un élève (l'effet est porté par `ent_cours_membre`).
    t("ent_edt_individuelle", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_individuelle_ligne", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 10, lot T4 : lectures de localisation d'un élève (qui, quand, pourquoi ; jamais le lieu).
    t("ent_edt_localisation_journal", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 10, lot T3 : journal du réel, lots et motifs internes (jamais exportés hors direction).
    t("ent_edt_lot", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_lot_cible", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_modification", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_modification_interne", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_piece", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_placement", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_placement_lieu", "emploi_du_temps_structure", Portee::Etablissement).export(),
    // Socle 10, lot T4 : lectures de présence d'un personnel (qui a regardé qui, quand).
    t("ent_edt_presence_journal", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_regeneration", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_edt_seance", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_seance_intervenant", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_seance_lieu", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_seance_public_fusion", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_signalement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_version", "emploi_du_temps_structure", Portee::Etablissement).export(),
    // Socle 10, lot T5 : historique des faits de publication.
    t("ent_edt_version_journal", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_version_perimetre", "emploi_du_temps_structure", Portee::Etablissement).export(),
    // Socle 10, lot T6 : contraintes d'établissement (aucune donnée de personne), campagnes et vœux des professeurs (le
    // commentaire et le motif codé ne sont lus que par la direction et le secrétariat).
    t("ent_edt_voeu", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_edt_voeu_campagne", "emploi_du_temps_structure", Portee::Etablissement).export(),
    t("ent_edt_voeu_journal", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_eff_constat", "dossier_eleve", Portee::Etablissement),
    t("ent_eff_ligne", "dossier_eleve", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne fille du constat (clé composite) : datée par le constat, en ajout seul"),
    t("ent_election", "etablissement", Portee::Etablissement),
    t("ent_election_agenda", "etablissement", Portee::Etablissement),
    t("ent_election_candidat", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_classe", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "périmètre d'une élection, daté par l'élection"),
    t("ent_election_conservation", "etablissement", Portee::Etablissement),
    t("ent_election_departage", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_diffusion", "etablissement", Portee::Etablissement),
    t("ent_election_electeur", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_emargement", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_journal", "etablissement", Portee::Etablissement),
    t("ent_election_liste", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_liste_acces", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_message", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_purge", "etablissement", Portee::Etablissement),
    t("ent_election_reclamation", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_recours", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_saisie", "etablissement", Portee::Etablissement),
    t("ent_election_siege", "etablissement", Portee::Etablissement).perso(),
    t("ent_election_voix", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "voix d'une saisie du bureau, datée par la saisie (`ent_election_saisie.saisi_le`)"),
    t("ent_eleve", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_assurance", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_bourse", "finances", Portee::Etablissement).perso().export(),
    t("ent_eleve_capacite", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_eleve_compte", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_confidentialite", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_contact_urgence", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_coordonnee", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_coordonnee_verification", "dossier_eleve", Portee::Etablissement).perso().neutralise(N_COORD),
    t("ent_eleve_dispense_repas", "vie_pratique", Portee::Etablissement).perso().sante().export(),
    t("ent_eleve_dispositif", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_eleve_document", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Objet).export(),
    t("ent_eleve_doublon", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_doublon_passage", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_enseignement", "structure_scolaire", Portee::Etablissement).perso().export(),
    t("ent_eleve_enseignement_a_traiter", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_eleve_enseignement_histo", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_eleve_enseignement_reprise", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_eleve_fusion", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_fusion_conflit", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_fusion_conflit_cle", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_fusion_doublon", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_fusion_ligne", "dossier_eleve", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par ent_eleve_fusion"),
    t("ent_eleve_fusion_ligne_cle", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_grille_repas", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_eleve_identifiant", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_identite", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_eleve_identite_a_traiter", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_eleve_identite_scellee", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_eleve_indicateur", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_eleve_inscription", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_inscription_a_traiter", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_eleve_interdiction", "vie_scolaire", Portee::Etablissement).perso().export(),
    t("ent_eleve_invitation", "dossier_eleve", Portee::Etablissement).perso().neutralise(N_ELINV),
    t("ent_eleve_lien", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_lien_ancien_compte", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_lien_decision", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_lien_droit", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_lien_finance", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_majorite_evenement", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_mobilite", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_modalite", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_eleve_non_doublon", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_numero_compteur", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur technique (numéro d'élève), valeur seule"),
    t("ent_eleve_opposition_sortie", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_eleve_option", "structure_scolaire", Portee::Etablissement).perso().export(),
    t("ent_eleve_option_a_traiter", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_eleve_option_annee", "structure_scolaire", Portee::Etablissement),
    t("ent_eleve_option_groupe", "structure_scolaire", Portee::Etablissement).perso().export(),
    t("ent_eleve_orphelin", "dossier_eleve", Portee::Etablissement).perso().exc(Exception::EtabNullable, "orphelins détectés dont l'établissement peut être inconnu"),
    t("ent_eleve_periode", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_photo", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Objet).export(),
    t("ent_eleve_photo_refus", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_proposition", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_eleve_proposition_champ", "dossier_eleve", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par la proposition"),
    // ADM-85 : relais de communication d'une famille (nom et téléphone d'un tiers), sans aucun droit.
    t("ent_eleve_relais", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_residence", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_residence_exception", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_eleve_scolarisation", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_scolarite_annee", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_scolarite_ecart", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_statut", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_eleve_statut_journal", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_email_change", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_entreprise", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_entreprise_contact", "stages", Portee::Etablissement).perso().export(),
    t("ent_entreprise_site", "stages", Portee::Etablissement),
    t("ent_equipe", "personnels", Portee::Etablissement).perso().export(),
    t("ent_equipe_membre", "personnels", Portee::Etablissement).perso().export(),
    // Socle 35, IN0 (DINC-07) : un compte rendu d'équipe de suivi cite souvent un diagnostic ; donnée de santé.
    t("ent_equipe_reunion", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_equipe_type", "personnels", Portee::Etablissement).exc(Exception::EtabNullable, "types d'équipes fournis par ScolIA (etablissement_id NULL autorisé), types propres par établissement"),
    t("ent_espace", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_ancrage", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_commentaire", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_conservation_reglage", "espaces", Portee::Etablissement),
    t("ent_espace_contentieux", "espaces", Portee::Etablissement).perso().export(),
    // Dérivés (aperçus, vignettes, texte extrait) : RECONSTRUCTIBLES (E12), régénérés après restauration ; jamais exportés.
    t("ent_espace_derive", "espaces", Portee::Etablissement).perso().fichiers(Fichiers::Reference),
    t("ent_espace_dossier", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_element", "espaces", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    // Intention d'un envoi direct (nom, dossier, élément visé) attachée à sa réservation de quota : l'effet de bord (l'envoi) est neutralisé
    // par la table de réservation ; ici il n'y a aucun état à suspendre.
    t("ent_espace_envoi", "espaces", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("intention d'envoi : l'état à suspendre est celui de ent_espace_reservation (neutralisée à la restauration)")),
    t("ent_espace_gel", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_journal", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_lot", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_lot_cible", "espaces", Portee::Etablissement).exc(Exception::SansHorodatage, "espaces visés par un lot, figés avec lui et datés par lui (propose_le, traite_le)"),
    t("ent_espace_masquage", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_membre_ajoute", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_membre_exclu", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_moderation_reglage", "espaces", Portee::Etablissement),
    t("ent_espace_occupation", "espaces", Portee::Etablissement),
    t("ent_espace_partage", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_quota_profil", "espaces", Portee::Etablissement),
    // Réservations de quota : état VOLATIL (E9) — une base restaurée ne doit garder aucun envoi « annoncé » ; elles sont libérées, jamais
    // supprimées, et les compteurs d'occupation sont recalculés par `espaces_reconcilier_occupation`.
    t("ent_espace_reservation", "espaces", Portee::Etablissement).perso().fichiers(Fichiers::Reference).neutralise(N_ESPACE_RESERVATION),
    t("ent_espace_role_calcule", "espaces", Portee::Etablissement),
    t("ent_espace_signalement", "espaces", Portee::Etablissement).perso().export(),
    t("ent_espace_version", "espaces", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_espace_version_figee", "espaces", Portee::Etablissement),
    t("ent_etablissement", "etablissement", Portee::Technique),
    t("ent_etablissement_domaine", "etablissement", Portee::Etablissement).exc(Exception::SansRls, "résolution hôte → établissement (D-012) : lue avant de connaître l'établissement"),
    t("ent_etablissement_jour_ouvre", "etablissement", Portee::Etablissement),
    t("ent_etablissement_mentions", "etablissement", Portee::Etablissement),
    t("ent_etablissement_parametre", "etablissement", Portee::Etablissement),
    t("ent_etablissement_profil", "etablissement", Portee::Etablissement),
    t("ent_etat_service", "personnels", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_eva_coef_matiere", "evaluations_pedagogie", Portee::Etablissement),
    // Journal des exports du personnel (format, classe, période, effectif, empreinte, auteur de l'export) : aucune note ni
    // donnée d'élève ; l'auteur de l'export est la personne exportée elle-même.
    // Suites V5 passe 6 (Faible 8) : exportable pour le membre du personnel qui a exporté, mais hors de l'extrait PAR ÉLÈVE.
    t("ent_eva_export", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .tout_exportable("journal des exports faits par la personne elle-même : aucune note, aucun élève nommé")
        .hors_export_par_eleve("journal du personnel (format, classe, effectif, empreinte, auteur de l'export) : aucun élève n'y est rattaché, l'extrait d'un élève ne le contient jamais"),
    t("ent_eva_regle", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_event_traitement", "communication_technique", Portee::Etablissement).neutralise(Neutralisation::JournalSeul("marqueurs « déjà traité » des consommateurs d'événements : à conserver pour ne pas rejouer")).exc(Exception::SansRls, "marqueurs d'idempotence relus par `rejouer_consommateur` en dehors d'un contexte d'établissement, avec ent_outbox"),
    t("ent_evt_invitation", "emploi_du_temps_structure", Portee::Etablissement).neutralise(N_EVTINV),
    t("ent_evt_invite", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_exa_amenagement_decision", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_amenagement_lecture", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_exa_amenagement_mesure", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_anonymat_levee", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_calendrier_date", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_campagne_eleve", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_candidat", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ccf_critere", "evaluations_pedagogie", Portee::Etablissement).exc(Exception::SansHorodatage, "grille de la situation (libellé, maximum, ordre), figée avec la situation : pas d'horodatage propre"),
    t("ent_exa_ccf_evaluateur", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ccf_evaluation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ccf_evaluation_critere", "evaluations_pedagogie", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "note d'un critère de la grille pour une évaluation : l'horodatage est celui de l'évaluation parente"),
    t("ent_exa_ccf_habilitation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ccf_pv_signature", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ccf_situation", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_centre_bordereau", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_centre_candidat", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_exa_centre_ouverture", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_centre_reception", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_centre_surveillant", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_exa_ceremonie", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_ceremonie_invite", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_ceremonie_lien", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_exa_ceremonie_opposition", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_certification_attestation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_certification_passage", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_certification_ref", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_copie", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_diplome", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_echange", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_emargement", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_epreuve", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_epreuve_commune", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_epreuve_public", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_erratum", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_erratum_lu", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_exa_fraude", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_fraude_signature", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_fraude_temoin", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_incident", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_indisponibilite", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_inscription", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_inscription_confirmation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_inscription_correction", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_inscription_option", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_inscription_signature", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_mesure_application", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_mesure_non_utilisee", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_mesure_ref", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_oral_jury", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_oral_jury_membre", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_oral_note", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_oral_note_critere", "evaluations_pedagogie", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "note d'un critère de l'oral : l'horodatage est celui de la note parente"),
    t("ent_exa_oral_passage", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_oral_question", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_oral_sujet", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_place", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_purge_rapport", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_regle", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_resultat_officiel", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_salle", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_session", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_exa_sujet", "evaluations_pedagogie", Portee::Etablissement).fichiers(Fichiers::Reference),
    t("ent_exa_sujet_acces", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_sujet_auteur", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_sujet_impression", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_surveillance", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exa_voisin_separe", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_exemplaire", "vie_pratique", Portee::Etablissement),
    t("ent_exemplaire_fait", "vie_pratique", Portee::Etablissement),
    t("ent_fac_echeance", "finances", Portee::Etablissement).perso().export(),
    t("ent_fac_encaissement", "finances", Portee::Etablissement).perso().export(),
    t("ent_fac_facture", "finances", Portee::Etablissement).perso().export(),
    t("ent_fac_ligne", "finances", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne de facture immuable : datée par la facture (période en dates)"),
    t("ent_fac_quittance", "finances", Portee::Etablissement).perso().export(),
    t("ent_fac_rappel", "finances", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("trace des rappels déjà émis ; l'émission passe par ent_outbox / ent_notification_envoi (neutralisés)")),
    t("ent_fac_sepa_mandat", "finances", Portee::Etablissement).perso().export(),
    t("ent_fac_sepa_prelevement", "finances", Portee::Etablissement).perso().neutralise(N_SEPA),
    t("ent_fermeture_historique", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_fiche_rentree", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_fiche_rentree_campagne", "dossier_personnes", Portee::Etablissement),
    t("ent_fiche_rentree_campagne_section", "dossier_personnes", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille de la campagne (clé composite) : datée par la campagne, figée à l'ouverture"),
    t("ent_fiche_rentree_enfant", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_fiche_rentree_section", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_fiche_sante", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_filiere", "structure_scolaire", Portee::Etablissement),
    t("ent_fin_alternance_conso", "finances", Portee::Etablissement).perso(),
    t("ent_fin_arret_prelevement", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_article", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_attestation", "finances", Portee::Etablissement).perso(),
    t("ent_fin_attestation_ligne", "finances", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne de détail de l'attestation (ajout seul), datée par l'attestation scellée"),
    t("ent_fin_bourse_bareme", "finances", Portee::Etablissement),
    t("ent_fin_caisse", "finances", Portee::Etablissement),
    t("ent_fin_caisse_comptage", "finances", Portee::Etablissement),
    t("ent_fin_caisse_mouvement", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_caisse_session", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_compte", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_compte_payeur", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_compte_protege", "finances", Portee::Etablissement).perso(),
    t("ent_fin_compteur", "finances", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur technique (numérotation), valeur seule"),
    t("ent_fin_consequence", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_contestation", "finances", Portee::Etablissement).perso(),
    t("ent_fin_controle_normal", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_credit_accord", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_credit_reserve", "finances", Portee::Etablissement),
    t("ent_fin_depot_externe", "finances", Portee::Etablissement).perso(),
    t("ent_fin_depot_organisme", "finances", Portee::Etablissement),
    t("ent_fin_designation", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_document", "finances", Portee::Etablissement).perso().fichiers(Fichiers::Bytea),
    t("ent_fin_ecart_payeur", "finances", Portee::Etablissement).perso(),
    t("ent_fin_echantillon", "finances", Portee::Etablissement),
    t("ent_fin_echeancier_type", "finances", Portee::Etablissement).exc(Exception::SansHorodatage, "paramétrage financier sans historique"),
    t("ent_fin_emetteur_piece", "finances", Portee::Etablissement).exc(Exception::SansHorodatage, "identité figée de l'émetteur, datée par la pièce (date d'émission)"),
    t("ent_fin_engagement", "finances", Portee::Etablissement).perso(),
    t("ent_fin_engagement_signataire", "finances", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "lien entre un engagement et son signataire, daté par l'engagement"),
    t("ent_fin_entite_facturation", "finances", Portee::Etablissement),
    t("ent_fin_enveloppe", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_exception", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_export", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_export_cohabitation", "finances", Portee::Etablissement).perso(),
    t("ent_fin_export_compteur", "finances", Portee::Etablissement),
    t("ent_fin_export_piece", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_famille_type", "finances", Portee::Etablissement),
    t("ent_fin_famille_type_enfant", "finances", Portee::Etablissement),
    t("ent_fin_grille_version", "finances", Portee::Etablissement),
    t("ent_fin_journal", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_lettrage", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_lot_report", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_mandat_defi", "finances", Portee::Etablissement).perso(),
    t("ent_fin_mandat_preuve", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_mandat_version", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_palier_relance", "finances", Portee::Etablissement).exc(Exception::SansHorodatage, "paramétrage financier sans historique"),
    t("ent_fin_parametres", "finances", Portee::Etablissement),
    t("ent_fin_periode", "finances", Portee::Etablissement).perso(),
    t("ent_fin_porte_monnaie", "finances", Portee::Etablissement).perso(),
    t("ent_fin_porte_monnaie_mouvement", "finances", Portee::Etablissement).perso(),
    t("ent_fin_porte_monnaie_tarif", "finances", Portee::Etablissement),
    t("ent_fin_prenotification", "finances", Portee::Etablissement).perso().neutralise(N_PRENOT),
    t("ent_fin_prise_en_charge", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_protection_reglage", "finances", Portee::Etablissement),
    t("ent_fin_rapprochement", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_recu", "finances", Portee::Etablissement).perso(),
    t("ent_fin_recu_ligne", "finances", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne de détail du reçu (ajout seul), datée par le reçu scellé"),
    t("ent_fin_reduction", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_reduction_eleve", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_reglement", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_reglement_annulation", "finances", Portee::Etablissement).perso(),
    t("ent_fin_rejet", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_relance", "finances", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("les relances sont proposées puis décidées par un humain : aucun envoi automatique")),
    t("ent_fin_relance_pause", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_releve", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_releve_ligne", "finances", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne d'un relevé importé (ajout seul), datée par l'import du relevé"),
    t("ent_fin_releve_profil", "finances", Portee::Etablissement),
    t("ent_fin_remise", "finances", Portee::Etablissement),
    t("ent_fin_remise_ligne", "finances", Portee::Etablissement),
    t("ent_fin_remise_refusee", "finances", Portee::Etablissement).perso(),
    t("ent_fin_reprise_rapport", "finances", Portee::Etablissement),
    t("ent_fin_reversement_tiers", "finances", Portee::Etablissement),
    t("ent_fin_seuil_emission", "finances", Portee::Etablissement),
    t("ent_fin_simulation", "finances", Portee::Etablissement),
    t("ent_fin_simulation_calcul", "finances", Portee::Etablissement),
    t("ent_fin_simulation_effectif", "finances", Portee::Etablissement),
    t("ent_fin_simulation_regle", "finances", Portee::Etablissement),
    t("ent_fin_solde_externe", "finances", Portee::Etablissement).perso(),
    t("ent_fin_tache", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_tarif", "finances", Portee::Etablissement),
    t("ent_fin_tarif_force", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_tiers", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_tranche_imposee", "finances", Portee::Etablissement).perso().export(),
    t("ent_fin_tranche_qf", "finances", Portee::Etablissement),
    t("ent_fonction", "personnels", Portee::Etablissement).exc(Exception::EtabNullable, "fonctions nationales/communes sans établissement (etablissement_id NULL autorisé)"),
    t("ent_formation_delegues", "etablissement", Portee::Etablissement),
    t("ent_formation_delegues_presence", "etablissement", Portee::Etablissement).perso(),
    t("ent_formulaire", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_formulaire_reponse", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_foyer", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_foyer_adresse", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_foyer_iban_histo", "finances", Portee::Etablissement).perso(),
    t("ent_foyer_membre", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_foyer_quotient", "finances", Portee::Etablissement).perso().export(),
    t("ent_frm_audience_critere", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "critère d'audience (ligne fille du formulaire), daté par le formulaire"),
    t("ent_frm_auteur", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_frm_cible", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_frm_condition", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "condition d'affichage (ligne fille de la question), figée avec la version publiée"),
    t("ent_frm_correction", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_frm_export", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_frm_file_anonyme", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "réponses anonymes mises à l'abri pendant un redémarrage : chiffrées, sans identité ni heure (anonymat)"),
    t("ent_frm_formulaire", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_frm_journal", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_frm_ligne", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne de grille (fille de la question), figée avec la version publiée"),
    t("ent_frm_option", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "option de réponse (fille de la question), figée avec la version publiée"),
    t("ent_frm_participation", "dossier_eleve", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "participation à un sondage anonyme : le jour seulement, jamais d'heure (corrélation avec l'écriture d'un lot)"),
    t("ent_frm_question", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "question (fille de la version), figée avec la version publiée"),
    t("ent_frm_section", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "section (fille de la version), figée avec la version publiée"),
    t("ent_frm_soumission", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_frm_soumission_anonyme", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "réponse anonyme : aucune identité, le jour d'écriture et un numéro de lot seulement (anonymat)"),
    t("ent_frm_valeur", "dossier_eleve", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "valeur de réponse (ligne fille de la soumission), datée par la soumission, en ajout seul"),
    t("ent_frm_valeur_anonyme", "dossier_eleve", Portee::Etablissement).exc(Exception::SansHorodatage, "valeur d'une réponse anonyme (ligne fille), sans heure ni identité, en ajout seul"),
    t("ent_frm_version", "dossier_eleve", Portee::Etablissement),
    t("ent_fs_aide_nature", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_aide_nature_remise", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_application", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_commission", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_commission_demande", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_decision", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_demande", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_exercice", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_instruction", "sante", Portee::Etablissement).perso().sante(),
    t("ent_fs_retrait", "sante", Portee::Etablissement).perso().sante(),
    t("ent_grille", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_grille_cible", "emploi_du_temps_structure", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (grille ↔ cible), datée par la grille"),
    t("ent_grille_creneau", "emploi_du_temps_structure", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille : datée par la grille horaire"),
    t("ent_grille_horaire", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_groupe", "structure_scolaire", Portee::Etablissement),
    t("ent_groupe_classe", "structure_scolaire", Portee::Etablissement),
    t("ent_groupe_responsable", "structure_scolaire", Portee::Etablissement).perso().export(),
    t("ent_habilitation_signature", "personnels", Portee::Etablissement).perso().export(),
    // Socle 30 (assistant IA), lot CH1 (2600) : réglages de l'IA de l'établissement (coupe-circuit, fournisseurs autorisés, tâches ouvertes,
    // ouverture aux familles et aux élèves, langues). Aucun contenu d'échange ici (conversations : CH5).
    // CH4b (2605) : marque « hors IA » d'un élève (R-CH31) ; suit l'élève, exportée avec son dossier.
    // CH6b (2603) : plans à étapes (codes seulement) et file volatile des tâches longues (vidée à la restauration).
    // CH10 (2608) : retours utile / pas utile avec motif de liste fermée, jamais de texte libre.
    // CH7b (2635) : entrées de documentation publique de l'établissement ; seuls l'auteur et le validateur sont des données de personne.
    // CH11 (2604) : compteurs de consommation du modèle (jour, personne, tâche), reconstructibles depuis le journal.
    // CH5a (2606, 2607) : conversations (texte scellé, propriétaire seul), préférences typées, trace de formation.
    t("ent_hono_lecture", "personnels", Portee::Etablissement).perso(),
    t("ent_hono_personne", "personnels", Portee::Etablissement).perso(),
    t("ent_hono_reglage", "personnels", Portee::Etablissement),
    t("ent_hono_verification", "personnels", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("vérifications d'honorabilité déjà faites, notées à la main : rien ne part")),
    // CH2 (2601) : journal de l'IA, ajout seul, sans contenu d'échange (acteur, tâche, mode, décision, mesure).
    t("ent_ia_consommation", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_conversation", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_documentation", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_exclusion", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_ia_formation", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_fournisseur_autorise", "conformite", Portee::Etablissement),
    t("ent_ia_incident", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_incident_acces", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_journal", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_journal_alerte", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_journal_capacite", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_journal_donnee", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_langue", "conformite", Portee::Etablissement),
    t("ent_ia_message", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_observation", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_ouverture", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_plan", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_plan_etape", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_preference", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_reglage", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_retour", "conformite", Portee::Etablissement).perso(),
    t("ent_ia_tache_file", "conformite", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_ia_tache_ouverte", "conformite", Portee::Etablissement),
    // MB1 (2227) : registre d'idempotence des écritures (réponses rejouées 24 h) ; jamais exporté (réponses d'API,
    // pas des données de la personne), vidé à la restauration (une écriture non rejouée est réémise par l'appareil).
    t("ent_idempotence_cle", "identite_acces", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_identite_journal", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_import_ligne", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_import_lot", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    // Socle 35, lot IN1 (6417) : réglages, référents, invités extérieurs, journal des accès (sans contenu).
    t("ent_inc_acces", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_accompagnement", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_application", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_avis", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_besoin_signale", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_bilan_demande", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_collectif", "dossier_eleve", Portee::Etablissement),
    t("ent_inc_collectif_eleve", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_delegation", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_demande_examen", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_demande_examen_mesure", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_dossier", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_dossier_etape", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_inclusion", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_inclusion_bilan", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_invite", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_invite_eleve", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_lecture_mesures", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_liaison", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_liaison_mesure", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_liaison_reponse", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_modele_traduit", "dossier_eleve", Portee::Etablissement),
    t("ent_inc_note_accompagnement", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_parametre", "dossier_eleve", Portee::Etablissement),
    t("ent_inc_plage", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_positionnement", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_ppre_objectif", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_referent", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_reprise", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_retour_eleve", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion_accuse", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion_bilan", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion_compte_rendu", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion_decision", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_reunion_participant", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_session_examen", "dossier_eleve", Portee::Etablissement),
    t("ent_inc_signalement", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_signature", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_tutorat", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_tutorat_rencontre", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_inc_version", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_inc_version_mesure", "dossier_eleve", Portee::Etablissement).perso().sante().export(),
    t("ent_indicateur_publie", "dossier_eleve", Portee::Etablissement),
    t("ent_individu_declaration", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_individu_lien", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_individu_proposition_ecartee", "dossier_personnes", Portee::Etablissement).perso(),
    t("ent_infirmerie_passage", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_infirmerie_passage_correction", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_info_comp_champ", "dossier_personnes", Portee::Etablissement),
    t("ent_info_comp_valeur", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_inscription_accord", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_accord_demande", "inscriptions", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_inscription_accord_trace", "inscriptions", Portee::Etablissement).perso().export(),
    // F8 : un avis interne n'est jamais rendu à la personne concernée (ni famille, ni candidat majeur).
    t("ent_inscription_avis", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_avis_externe", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_campagne", "inscriptions", Portee::Etablissement),
    t("ent_inscription_campagne_niveau", "inscriptions", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille : datée par la campagne d'inscription"),
    t("ent_inscription_campagne_piece", "inscriptions", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par la campagne d'inscription"),
    t("ent_inscription_campagne_version", "inscriptions", Portee::Etablissement),
    t("ent_inscription_commission", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_commission_dossier", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_condition", "inscriptions", Portee::Etablissement).perso().export().hors_export(&["motif", "remplie_par", "source_ref"])
        // Passe 3 (M-D) : une condition naît d'une décision d'admission ; elle n'est exportée qu'une fois **cette
        // décision publiée** et tant qu'aucune décision plus récente n'attend sa publication (le `libelle` d'une
        // réserve ne quitte jamais une décision que la famille n'a pas lue). Passe 4 (M4) : seul le **bout de chaîne**
        // compte (décision sans successeur) ; une décision remplacée avant publication ne bloque plus rien.
        .export_si("EXISTS (SELECT 1 FROM ent_inscription_decision d WHERE d.etablissement_id = x.etablissement_id AND d.dossier_id = x.dossier_id AND d.publiee_le IS NOT NULL AND d.sens IN ('admis', 'admis_sous_reserve')) AND NOT EXISTS (SELECT 1 FROM ent_inscription_decision p WHERE p.etablissement_id = x.etablissement_id AND p.dossier_id = x.dossier_id AND p.publiee_le IS NULL AND p.caduque_le IS NULL AND NOT EXISTS (SELECT 1 FROM ent_inscription_decision s WHERE s.etablissement_id = p.etablissement_id AND s.remplace_decision_id = p.id))"),
    // Journal des levées (motif, auteur) : interne, jamais exporté.
    t("ent_inscription_condition_levee", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_condition_param", "inscriptions", Portee::Etablissement),
    // Prospects (I10) : saisis par le secrétariat, purgés après trois ans sans geste.
    t("ent_inscription_contact", "inscriptions", Portee::Etablissement).perso(),
    // F8 : le motif interne ne quitte jamais le personnel ; le déport (identité d'un agent) et le procès-verbal de
    // commission (document collectif de l'établissement) ne sont pas exportés non plus.
    t("ent_inscription_contrat", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_decision", "inscriptions", Portee::Etablissement).perso().export()
        .hors_export(&["motif_interne", "decide_par", "publiee_par", "commission_id", "publication_prevue_le", "origine",
                       "remplace_decision_id", "depassement_capacite", "alternative", "caduque_le", "caduque_motif"])
        .export_si("x.publiee_le IS NOT NULL"),
    t("ent_inscription_declaration_responsable", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_demarche", "inscriptions", Portee::Etablissement),
    t("ent_inscription_deport", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_dossier", "inscriptions", Portee::Etablissement).perso().export()
        // État interne, rang brut, motif et auteur de la décision : ce que la famille lit est l'état **visible**
        // (`visibilite_famille_tx`, rang `rang_famille_tx`), assemblé par l'extrait, jamais ces colonnes (D-069 M-D).
        .hors_export(&["decision_motif", "decide_par", "etat", "etat_avant_blocage", "statut", "rang_attente", "ordre_attente", "offre_attente_id", "echeance_famille",
                       // Passe 3 : posés par les transitions d'une décision (motif communiqué, vœu retenu, date) avant
                       // sa publication ; aucune règle de ligne ne sépare le cas, la colonne sort en entier.
                       "voeu_retenu_id", "clos_le", "motif_cloture", "decide_le"]),
    t("ent_inscription_envoi", "inscriptions", Portee::Etablissement).perso().neutralise(N_INSENVOI).exc(Exception::SansRls, "worker d'envoi des e-mails d'inscription : relève les envois dus de tous les établissements en un lot (`FOR UPDATE SKIP LOCKED`)"),
    t("ent_inscription_fermeture", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_invitation", "inscriptions", Portee::Etablissement).perso().neutralise(N_INSINV).exc(Exception::SansRls, "jeton d'invitation résolu avant de connaître l'établissement (lien reçu par e-mail) ; relue aussi par le worker d'envoi transverse"),
    t("ent_inscription_lien_attente", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_offre", "inscriptions", Portee::Etablissement),
    t("ent_inscription_offre_historique", "inscriptions", Portee::Etablissement),
    t("ent_inscription_offre_unite", "inscriptions", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille : datée par l'offre"),
    t("ent_inscription_parametre_lien", "inscriptions", Portee::Etablissement),
    t("ent_inscription_piece", "inscriptions", Portee::Etablissement).perso().fichiers(Fichiers::Reference).export(),
    t("ent_inscription_piece_regle", "inscriptions", Portee::Etablissement).export(),
    t("ent_inscription_piece_regle_condition", "inscriptions", Portee::Etablissement).export().exc(Exception::SansHorodatage, "ligne fille : datée par la règle de pièce"),
    t("ent_inscription_prevision_instantane", "inscriptions", Portee::Etablissement),
    t("ent_inscription_prolongation", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_proposition_place", "inscriptions", Portee::Etablissement).perso().export().hors_export(&["motif", "envoyee_par", "rang_au_moment", "place_no", "origine", "designee_le"])
        // Passe 3 (M-D) : la famille ne lit que les propositions **envoyées** et leur suite ; une place désignée, écartée
        // ou annulée est interne (elle porte une décision parfois non publiée).
        .export_si("x.statut IN ('envoyee', 'acceptee', 'declinee', 'expiree')"),
    t("ent_inscription_recours", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_reference_compteur", "inscriptions", Portee::Etablissement).exc(Exception::SansHorodatage, "compteur technique (références de dossier), valeur seule"),
    t("ent_inscription_reprise_rapport", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_resolution", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_responsable", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_session_candidat", "inscriptions", Portee::Etablissement).perso(),
    t("ent_inscription_session_test", "inscriptions", Portee::Etablissement),
    t("ent_inscription_suivi", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_inscription_suivi_dossier", "inscriptions", Portee::Etablissement).perso().export().hors_export(&["texte", "auteur_user_id", "decision_id", "visible_famille"])
        // Une ligne rattachée à une décision n'est exportée qu'une fois cette décision publiée : ni `statut_avant` ni
        // `statut_apres` d'un changement d'état encore caché à la famille (D-069 M-D).
        .export_si("x.visible_famille AND (x.decision_id IS NULL OR EXISTS (SELECT 1 FROM ent_inscription_decision d WHERE d.etablissement_id = x.etablissement_id AND d.id = x.decision_id AND d.publiee_le IS NOT NULL))"),
    t("ent_inscription_voeu", "inscriptions", Portee::Etablissement).perso().export()
        // Passe 3 (M-D) : `retenu` / `non_retenu` est posé par la décision, avant sa publication ; le statut sort en entier.
        .hors_export(&["statut"])
        // Passe 4 (M3) : un vœu **créé par une décision** (`origine = 'decision'`) porte l'offre et le rang que la famille n'a
        // pas encore lus ; il n'est exporté qu'une fois **une décision publiée** du dossier retient cette offre.
        .export_si("x.origine = 'famille' OR EXISTS (SELECT 1 FROM ent_inscription_decision d WHERE d.etablissement_id = x.etablissement_id AND d.dossier_id = x.dossier_id AND d.offre_id = x.offre_id AND d.publiee_le IS NOT NULL)"),
    t("ent_instance", "etablissement", Portee::Etablissement),
    t("ent_instance_delegation", "etablissement", Portee::Etablissement),
    t("ent_instance_reglage", "etablissement", Portee::Etablissement),
    t("ent_instance_siege", "etablissement", Portee::Etablissement),
    t("ent_internat_absence", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_affectation", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_alerte_surveillance", "vie_pratique", Portee::Etablissement),
    t("ent_internat_appel", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_appel_attendu", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_appel_rappel", "vie_pratique", Portee::Etablissement),
    t("ent_internat_astreinte", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_astreinte_alerte", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_astreinte_manquante", "vie_pratique", Portee::Etablissement),
    t("ent_internat_besoin_encadrement", "vie_pratique", Portee::Etablissement),
    // Passe 2 (M5) : la nature « interdiction_auteur » et la note de clôture révèlent la cause d'un blocage (donnée de protection).
    t("ent_internat_bilan", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_bilan_ligne", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_cas", "vie_pratique", Portee::Etablissement).perso().export().hors_export(&["nature", "issue_note"]),
    t("ent_internat_cas_etape", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_chambre", "vie_pratique", Portee::Etablissement),
    t("ent_internat_cloture_annee", "vie_pratique", Portee::Etablissement),
    t("ent_internat_correspondant", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_derogation", "vie_pratique", Portee::Etablissement).perso().export(),
    // M10 (règle 3) : l'export de portabilité d'une personne ne contient ni texte libre ni autre élève. Un événement de nuit
    // (nature, niveau, mesures : circonstances impliquant d'autres élèves) et ses compléments (texte libre) n'en font pas
    // partie ; la participation propre de l'élève (`ent_internat_evenement_participant`) reste exportée.
    t("ent_internat_evenement", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_evenement_complement", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_evenement_participant", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_exercice", "vie_pratique", Portee::Etablissement),
    t("ent_internat_exercice_rappel", "vie_pratique", Portee::Etablissement),
    t("ent_internat_honorabilite", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_honorabilite_lecture", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_i3_fait", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_installation_campagne", "vie_pratique", Portee::Etablissement),
    t("ent_internat_installation_creneau_ferme", "vie_pratique", Portee::Etablissement),
    t("ent_internat_installation_jour", "vie_pratique", Portee::Etablissement),
    t("ent_internat_installation_reservation", "vie_pratique", Portee::Etablissement).perso().export().hors_export(&["par_user_id", "annule_par"]),
    t("ent_internat_interdiction_contact", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_lecture_sensible", "vie_pratique", Portee::Etablissement).perso(),
    // M10 : le fait de liaison (code, nuit) est exporté, jamais son texte libre.
    t("ent_internat_liaison", "vie_pratique", Portee::Etablissement).perso().export().hors_export(&["texte"]),
    t("ent_internat_liaison_code", "vie_pratique", Portee::Etablissement),
    t("ent_internat_liaison_fait", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_liste", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_liste_chambre", "vie_pratique", Portee::Etablissement),
    t("ent_internat_lit", "vie_pratique", Portee::Etablissement),
    t("ent_internat_nuit_exceptionnelle", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_nuit_mois", "vie_pratique", Portee::Etablissement).perso().export().hors_export(&["calcule_par"]),
    t("ent_internat_nuit_non_servie", "vie_pratique", Portee::Etablissement),
    t("ent_internat_parametres", "vie_pratique", Portee::Etablissement),
    t("ent_internat_parametres_vie", "vie_pratique", Portee::Etablissement),
    t("ent_internat_permission", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_perte_droit_fait", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_preoccupation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_presence", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_presence_fait", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_procedure_etape", "vie_pratique", Portee::Etablissement),
    t("ent_internat_procedure_version", "vie_pratique", Portee::Etablissement),
    t("ent_internat_purge", "vie_pratique", Portee::Etablissement),
    t("ent_internat_registre", "vie_pratique", Portee::Etablissement),
    t("ent_internat_registre_ligne", "vie_pratique", Portee::Etablissement).perso().export().hors_export(&["responsables"]),
    t("ent_internat_retrait", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_rythme", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_sejour", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_separation_rentree", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_service_nuit", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_sortie", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_sortie_groupe", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_sortie_groupe_accord_hors_ligne", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_sortie_groupe_encadrant", "vie_pratique", Portee::Etablissement),
    t("ent_internat_sortie_groupe_fait", "vie_pratique", Portee::Etablissement).perso(),
    // Passe 2 (M5) : `motif_code` (interdiction, désaccord connu, majorité) est la cause d'un blocage, `reponse_user_id` le
    // compte qui a répondu : ni l'un ni l'autre ne sortent dans l'export de portabilité.
    t("ent_internat_sortie_groupe_participant", "vie_pratique", Portee::Etablissement)
        .perso()
        .export()
        .hors_export(&["motif_code", "reponse_user_id"]),
    t("ent_internat_sortie_type", "vie_pratique", Portee::Etablissement),
    t("ent_internat_suivi", "vie_pratique", Portee::Etablissement).perso().export(),
    // F5 : le tiers reçoit sa propre fiche (personne, dates, état), jamais le motif écrit ni le titulaire qui l'a demandé.
    t("ent_internat_temps", "vie_pratique", Portee::Etablissement),
    t("ent_internat_temps_participant", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_tiers_autorise", "vie_pratique", Portee::Etablissement)
        .perso()
        .export()
        .hors_export(&["motif", "demande_par_personne_id"]),
    t("ent_internat_transmission", "vie_pratique", Portee::Etablissement),
    t("ent_internat_type_appel_actif", "vie_pratique", Portee::Etablissement),
    t("ent_internat_vigilance", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_internat_voeu_cohabitation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_internat_zone", "vie_pratique", Portee::Etablissement),
    t("ent_inv_evenement", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_inv_invite", "emploi_du_temps_structure", Portee::Etablissement).perso().export().hors_export(&["lien_hash"]).neutralise(N_INVLIEN),
    t("ent_inv_reponse", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_ip_dossier", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_dossier_preoccupation", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_empechement", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_information_titulaires", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_modele", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_piece", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_redacteur", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_retour", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_transmission", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_validation", "sante", Portee::Etablissement).perso().sante(),
    t("ent_ip_version", "sante", Portee::Etablissement).perso().sante(),
    t("ent_jalon", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_jalon_etape", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_jalon_journal", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_jeune_aptitude", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_jour_calendrier", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_journal_modif", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_lien_attente", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_lieu", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_login_guard", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE),
    t("ent_mail_outbox", "communication_technique", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("journal des envois déjà tentés (dry_run/sent/failed) : aucun état « à envoyer », rien à suspendre")),
    // Mandat d'une personne (élu, membre de droit) : donnée personnelle ; l'export de portabilité des élus arrive avec DEM13 (§24.1).
    t("ent_mairie_envoi", "vie_scolaire", Portee::Etablissement).neutralise(Neutralisation::JournalSeul("date notée d'une liste remise à la mairie par la direction : l'ENT n'envoie rien")),
    t("ent_mandat", "etablissement", Portee::Etablissement).perso(),
    t("ent_mandat_sepa_demande", "finances", Portee::Etablissement).perso().export(),
    t("ent_manuel_accuse", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_manuel_campagne", "vie_pratique", Portee::Etablissement),
    t("ent_manuel_kit", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_manuel_passage", "vie_pratique", Portee::Etablissement),
    t("ent_manuel_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_manuel_remise", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_manuel_titre", "vie_pratique", Portee::Etablissement),
    t("ent_maquette_horaire", "structure_scolaire", Portee::Etablissement),
    t("ent_materiel_bien", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_cles_attribution", "vie_pratique", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "attribution d'un casier, datée par sa période (du, au)"),
    t("ent_materiel_cles_casier", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "casier (numéro, lieu, état) : configuration versionnée, sans horodatage"),
    t("ent_materiel_cles_cle", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "complément du bien `cle` (type) : l'horodatage est celui du bien"),
    t("ent_materiel_cles_ouvre", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison clé et serrure"),
    t("ent_materiel_cles_perte", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_cles_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_cles_remise", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_materiel_cles_serrure", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "organigramme des serrures (configuration)"),
    t("ent_materiel_cles_trousseau", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "composition des trousseaux (configuration)"),
    t("ent_materiel_cles_trousseau_cle", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison clé et trousseau"),
    t("ent_materiel_conventions", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_conventions_creneau", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "créneaux d'une convention (datée par la convention)"),
    t("ent_materiel_conventions_preventif", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_conventions_preventif_passage", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_conventions_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_conventions_reservation", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "liaison convention et réservation"),
    t("ent_materiel_duree_pret", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "réglage (catégorie, durée habituelle), remplacé sur place, sans donnée de personne"),
    t("ent_materiel_etat_lieux", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_intervention", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_intervention_suivi", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_inventaire", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_journal", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pertes_bareme", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pertes_dossier", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_materiel_pertes_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pilotage_cfc_ligne", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pilotage_cfc_periode", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pilotage_cfc_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pilotage_conservation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pilotage_consultation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pointage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_pret", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_materiel_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_rentree_besoin", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_rentree_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_rentree_tache", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_resa_carnet", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_resa_conflit", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_resa_mise_en_place", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_resa_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_resa_retrait", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_resa_vehicule", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "fiche des véhicules (configuration)"),
    t("ent_materiel_reservation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_commission", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_controle", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_dgi", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_passage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_prescription", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_registre", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_securite_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_sortie_bien", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_sortie_effacement", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_sortie_reglage", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_materiel_sous_categorie", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_stock", "vie_pratique", Portee::Etablissement),
    t("ent_materiel_stock_mouvement", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_matiere", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_matiere_fusion", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_matiere_fusion_ligne", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_mef", "structure_scolaire", Portee::Etablissement),
    t("ent_membership", "identite_acces", Portee::Etablissement).perso().export().exc(Exception::SansRls, "lu à l'authentification, avant le choix d'établissement (un compte peut appartenir à plusieurs établissements, D-013) : ses adhésions sont listées toutes ensemble"),
    t("ent_membership_casquette", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_menu_cantine", "vie_pratique", Portee::Etablissement),
    t("ent_metier_event", "communication_technique", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("journal des faits métier ; la distribution est pilotée par ent_outbox (neutralisé)")).exc(Exception::SansRls, "journal d'événements lu par le distributeur transverse (jointure avec ent_outbox, tous établissements) ; écrit par les services dans leur transaction"),
    t("ent_migration_appliquee", "plateforme", Portee::Technique),
    t("ent_mission", "personnels", Portee::Etablissement).perso().export(),
    t("ent_mission_perimetre", "personnels", Portee::Etablissement).perso().export(),
    t("ent_mission_type", "personnels", Portee::Etablissement).exc(Exception::EtabNullable, "types de missions fournis par ScolIA (etablissement_id NULL autorisé), copiés ou désactivés par établissement"),
    t("ent_mob_appareil", "identite_acces", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_mob_bail", "identite_acces", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_mob_ordre_purge", "identite_acces", Portee::Etablissement).perso(),
    // MB4c (2223) : politique mobile de l'établissement (réglages, aucune donnée de personne).
    t("ent_mob_politique", "identite_acces", Portee::Etablissement),
    // MB7 (2224 à 2226) : baux hors ligne, ordres de purge (rejoués après restauration), plafonds de l'établissement.
    t("ent_mob_profil_reglage", "identite_acces", Portee::Etablissement),
    t("ent_module_etablissement", "etablissement", Portee::Etablissement),
    t("ent_msg", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_accuse", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_annulation_garde", "messagerie", Portee::Etablissement),
    t("ent_msg_astreinte", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_boite", "messagerie", Portee::Etablissement),
    t("ent_msg_boite_designation", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_boite_horaire", "messagerie", Portee::Etablissement).exc(Exception::SansHorodatage, "plage horaire d'une boîte : valeur de paramétrage remplacée en bloc, sans historique propre"),
    t("ent_msg_boite_mission", "messagerie", Portee::Etablissement).exc(Exception::SansHorodatage, "liaison boîte ↔ type de mission : la date utile est celle de la mission (socle 6)"),
    t("ent_msg_brouillon", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_carte_action", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_carte_document", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_charte", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_charte_acceptation", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_charte_supervision", "messagerie", Portee::Etablissement),
    t("ent_msg_comportement", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_etiquette", "messagerie", Portee::Etablissement).exc(Exception::SansHorodatage, "liste courte d'étiquettes d'une boîte : paramétrage sans date"),
    t("ent_msg_fil", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_fil_eleve", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_gel", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_gel_revue", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_groupe", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_groupe_etat", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_groupe_message", "messagerie", Portee::Etablissement).perso().export().tout_exportable("chaque message a été écrit ou reçu par la personne ; l'export ne rend que les siens").hors_export_par_eleve("fil collectif sans élève propre : l'export par personne le porte"),
    t("ent_msg_groupe_signalement", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_journal_sensible", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_lecture", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_lien_decision", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_lot", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_lot_eleve", "messagerie", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "liaison lot ↔ élève : la date est celle du lot (`ent_msg_lot.cree_le`)"),
    t("ent_msg_modele", "messagerie", Portee::Etablissement),
    t("ent_msg_mot", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_mot_signature", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_note_interne", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_participant", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_passage", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_piece", "messagerie", Portee::Etablissement).perso().fichiers(Fichiers::ObjetAvecResidu).export(),
    t("ent_msg_piece_acces", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_purge_garde", "messagerie", Portee::Etablissement),
    t("ent_msg_purge_lot", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_purge_lot_fil", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_redirection", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_reexamen", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_referent", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_reglage", "messagerie", Portee::Etablissement),
    t("ent_msg_reglage_version", "messagerie", Portee::Etablissement),
    t("ent_msg_relance", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_reprise_rapport", "messagerie", Portee::Etablissement),
    t("ent_msg_restriction", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_signalement", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_telephone", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_msg_traduction", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_traduction_reglage", "messagerie", Portee::Etablissement),
    t("ent_msg_traitement", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_traitement_etiquette", "messagerie", Portee::Etablissement).exc(Exception::SansHorodatage, "liaison traitement ↔ étiquette : la date est celle du traitement (`maj_le`)"),
    t("ent_msg_transfert", "messagerie", Portee::Etablissement).perso(),
    t("ent_msg_version", "messagerie", Portee::Etablissement).perso().export(),
    t("ent_niveau", "structure_scolaire", Portee::Etablissement),
    // Suites V5 passe 5 (F4) : table de REPRISE des appréciations (écrite par le conseil de classe et l'ancien module de notes),
    // lue par le bulletin ; elle n'a ni état, ni date de clôture : exportée telle quelle, elle contournait la règle E1 de
    // `eva_appreciation` (texte pas encore remis à la famille). Retirée de l'export jusqu'à G3 (qui exportera le bulletin figé,
    // c'est-à-dire ce que la famille a reçu) ; `eva_appreciation`, conditionnée, porte l'appréciation remise.
    t("ent_note_appreciation", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Suites V5 passe 6 (Moyen 5, D-069 : on n'exporte que ce que la famille voit, rien de visible ne disparaît). Archive des
    // notes de l'ancienne grille, reprise dans `eva_resultat` : une note n'entre dans l'extrait que si son devoir historique
    // est PUBLIÉ (même règle que la reprise : sans publication explicite, visible dès sa création ; en publication explicite,
    // visible quand `publie_le` est posé). Une note sans devoir n'a jamais été reprise ni montrée : exclue. Ni l'auteur de la
    // saisie, ni le dernier éditeur.
    t("ent_note_archive", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["auteur_user_id", "updated_by_user_id"])
    // Contre-revue du pilote (passe 6, M-D) : l'archive est figée, la publication vit ensuite dans l'évaluation reprise (même
    // identifiant que le devoir, 472). Si l'évaluation reprise existe et n'est plus publiée (retrait), la note ne sort plus,
    // comme `eva_resultat`. Si la reprise a refusé le devoir (aucune évaluation), la note vue par la famille dans l'ancienne
    // grille reste exportée (D-069 : rien de visible ne disparaît).
        .export_si("x.devoir_id IS NOT NULL AND EXISTS (SELECT 1 FROM ent_devoir_archive d WHERE d.etablissement_id = x.etablissement_id AND d.id = x.devoir_id AND (NOT d.publication_explicite OR d.publie_le IS NOT NULL)) AND NOT EXISTS (SELECT 1 FROM eva_evaluation e WHERE e.etablissement_id = x.etablissement_id AND e.id = x.devoir_id AND NOT (e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee')))"),
    // Journal des corrections d'une note après clôture (motifs, auteurs, valeurs avant/après, y compris sur des notes jamais
    // publiées) : interne, comme `eva_resultat_historique`. La note corrigée visible est dans `ent_note_archive`.
    t("ent_note_correction", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Copies de notes écartées lors du dédoublonnage (D8) : rebuts techniques, jamais montrés à la famille : hors export.
    t("ent_note_doublon_archive", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Registre des périodes de notes de l'établissement (code, libellé, dates) : sans `eleve_id`, aucune donnée d'élève.
    t("ent_note_periode", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export_par_eleve("registre des périodes de notes de l'établissement (code, libellé, dates) : sans eleve_id, jamais dans l'extrait d'un élève"),
    t("ent_note_periode_journal", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_notification", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_notification_envoi", "communication_technique", Portee::Etablissement).perso().neutralise(N_NOTIF),
    t("ent_notification_plafond", "communication_technique", Portee::Etablissement).perso(),
    t("ent_npec_bareme", "dossier_eleve", Portee::Etablissement),
    t("ent_ntf_a_prevenir", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_avis", "communication_technique", Portee::Etablissement).perso().neutralise(N_NTF_AVIS),
    t("ent_ntf_avis_param", "communication_technique", Portee::Etablissement).exc(Exception::SansHorodatage, "paramètres typés d'un avis (identifiants), datés par l'avis"),
    t("ent_ntf_budget", "communication_technique", Portee::Etablissement),
    t("ent_ntf_canal_suspendu", "communication_technique", Portee::Etablissement),
    t("ent_ntf_conservation", "communication_technique", Portee::Etablissement),
    t("ent_ntf_correction", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_desabonnement_compte", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_destinataire", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_diffusion", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_diffusion_cible", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_gel", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_lien", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_nature_etab", "communication_technique", Portee::Etablissement),
    t("ent_ntf_opposition", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_parametre", "communication_technique", Portee::Etablissement),
    t("ent_ntf_preference", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_ntf_purge_gel", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_purge_passage", "communication_technique", Portee::Etablissement),
    t("ent_ntf_reglage_personne", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_ntf_remise", "communication_technique", Portee::Etablissement).perso().neutralise(N_NTF_REMISE),
    t("ent_ntf_resume", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_retour", "communication_technique", Portee::Etablissement),
    t("ent_ntf_sms_entrant", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_suivi_eleve", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_suivi_nature", "communication_technique", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne de détail d'un suivi daté (cree_le du suivi), clé (suivi, nature)"),
    t("ent_ntf_trace", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_urgence", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_urgence_cible", "communication_technique", Portee::Etablissement).perso(),
    t("ent_ntf_urgence_modele", "communication_technique", Portee::Etablissement),
    t("ent_ntf_urgence_preparation", "communication_technique", Portee::Etablissement).perso(),
    t("ent_objet", "dossier_eleve", Portee::Etablissement).perso().fichiers(Fichiers::Objet).export(),
    t("ent_offre_cible", "structure_scolaire", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (offre ↔ cible), datée par l'offre"),
    t("ent_offre_enseignement", "structure_scolaire", Portee::Etablissement),
    t("ent_offre_groupe", "structure_scolaire", Portee::Etablissement),
    t("ent_offre_incompatibilite", "structure_scolaire", Portee::Etablissement),
    t("ent_offre_prerequis", "structure_scolaire", Portee::Etablissement),
    t("ent_offre_regle_choix", "structure_scolaire", Portee::Etablissement),
    t("ent_offre_regle_choix_offre", "structure_scolaire", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (règle ↔ offre), datée par la règle"),
    t("ent_oidc_identity", "identite_acces", Portee::CompteMultiEtablissement).perso().export(),
    t("ent_oidc_provider", "identite_acces", Portee::Etablissement).exc(Exception::SansRls, "résolu par fournisseur avant toute authentification (SSO OIDC) : l'établissement n'est pas encore connu"),
    t("ent_oidc_state", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_opco_echeance", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_opco_facture", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_opco_facture_suivi", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_opco_prise_en_charge", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_opco_reglage", "dossier_eleve", Portee::Etablissement),
    t("ent_organisme", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_organisme_contact", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_ori_activite", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_activite_encadrant", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_activite_intervenant", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_activite_public", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_admission", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_aff_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_aff_resultat", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_aff_suivi", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_aff_trace", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_aff_voeu", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_avis_chef", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_avis_chef_valeur", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_calendrier_date", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_campagne_mode", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_carnet_commentaire", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_carnet_entree", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_consentement_ancien", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_devenir", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_entretien", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_fait_psy", "evaluations_pedagogie", Portee::Etablissement).perso().export().export_si("x.retire_le IS NULL AND x.avec_famille"),
    t("ent_ori_fiche_avenir", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_fiche_avenir_champ", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_fiche_avenir_valeur", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_fiche_delegation", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_fiche_demande", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_fiche_lecture", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_fiche_source_choix", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_formation_cible", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_intervenant", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_lien", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_ori_parametre_annee", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_participation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_plan_niveau", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_psup_voeu", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_rencontre", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_rencontre_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_ori_reorientation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_suivi", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_suivi_action", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_ori_type_activite", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_orientation_avis", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_outbox", "communication_technique", Portee::Etablissement).perso().neutralise(N_OUTBOX).exc(Exception::SansRls, "distributeur d'événements transverse : un lot lit les événements de tous les établissements (`distribuer_un_lot`), le contexte est posé par événement dans `traiter_par`"),
    t("ent_outbox_agregat", "communication_technique", Portee::Etablissement).neutralise(Neutralisation::JournalSeul("compteur de séquence par agrégat : à conserver, sinon l'ordre des événements se rompt")).exc(Exception::SansRls, "compteur de séquence tenu par le distributeur transverse d'événements (mêmes accès que ent_outbox)").exc(Exception::SansHorodatage, "compteur technique (séquence par agrégat), valeur seule"),
    t("ent_pai", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_pai_piece", "sante", Portee::Etablissement).perso().sante().fichiers(Fichiers::ObjetAvecResidu).export(),
    t("ent_pai_signature", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_pai_version_instantane", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_paie_absence_liaison", "paie_rh", Portee::Etablissement),
    t("ent_paie_annualisation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_arret", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_bulletin", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_bulletin_consultation", "paie_rh", Portee::Etablissement).perso(),
    // PDF du bulletin validé, écrit une fois et relu tel quel (preuve) : à sortir en stockage objet avec les autres (E5).
    t("ent_paie_bulletin_fige", "paie_rh", Portee::Etablissement).perso().fichiers(Fichiers::Bytea),
    t("ent_paie_bulletin_lecture", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_bulletin_ligne", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_bulletin_reference", "paie_rh", Portee::Etablissement),
    t("ent_paie_bulletin_variable", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_calcul", "paie_rh", Portee::Etablissement),
    t("ent_paie_campagne_etape", "paie_rh", Portee::Etablissement),
    t("ent_paie_comparaison", "paie_rh", Portee::Etablissement),
    t("ent_paie_compte_schema", "paie_rh", Portee::Etablissement),
    t("ent_paie_cp_indemnite", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_cumul", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_ecart", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_ecriture_transmise", "paie_rh", Portee::Etablissement),
    t("ent_paie_ijss", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_maintien_regle", "paie_rh", Portee::Etablissement),
    t("ent_paie_note_version", "paie_rh", Portee::Etablissement),
    t("ent_paie_officiel_bulletin", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_officiel_ligne", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_organisme_reglement", "paie_rh", Portee::Etablissement),
    t("ent_paie_param_employeur", "paie_rh", Portee::Etablissement),
    t("ent_paie_parametre", "paie_rh", Portee::ReferentielGlobal),
    t("ent_paie_profil", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_provision_cp", "paie_rh", Portee::Etablissement),
    t("ent_paie_regularisation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_solde_sortie", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_taux_pas", "paie_rh", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "taux reçu (ajout seul), daté par sa date d'effet et le retour DSN qui le porte"),
    t("ent_paie_taxe_salaires", "paie_rh", Portee::Etablissement),
    t("ent_paie_virement_ligne", "paie_rh", Portee::Etablissement).perso(),
    t("ent_paie_virement_lot", "paie_rh", Portee::Etablissement),
    t("ent_param_eleve_champ", "structure_scolaire", Portee::Etablissement),
    t("ent_param_eleve_fuseau", "structure_scolaire", Portee::Etablissement),
    t("ent_param_eleve_numero", "structure_scolaire", Portee::Etablissement),
    t("ent_param_eleve_profil", "structure_scolaire", Portee::Etablissement),
    t("ent_param_eleve_regime", "structure_scolaire", Portee::Etablissement),
    t("ent_param_eleve_regle_auto", "structure_scolaire", Portee::Etablissement),
    t("ent_param_etab", "etablissement", Portee::Etablissement),
    t("ent_parametre", "etablissement", Portee::Etablissement),
    t("ent_parcours", "documents", Portee::Etablissement).perso().export(),
    t("ent_parcours_attribution", "documents", Portee::Etablissement).perso().export(),
    t("ent_parcours_collaborateur", "documents", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "liaison parcours et collaborateur (clé composite) : l'horodatage est porté par `ent_parcours`"),
    t("ent_parcours_ligne", "documents", Portee::Etablissement).perso().export(),
    t("ent_parcours_signataire", "documents", Portee::Etablissement).perso().export(),
    t("ent_part_acces", "periscolaire", Portee::Etablissement),
    t("ent_part_convention", "periscolaire", Portee::Etablissement).perso(),
    t("ent_part_date", "periscolaire", Portee::Etablissement),
    t("ent_part_inscription", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_part_offre", "periscolaire", Portee::Etablissement),
    t("ent_passkey_challenge", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_passkey_credential", "identite_acces", Portee::CompteMultiEtablissement).perso().export().avec_etab(),
    t("ent_password_reset", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE),
    t("ent_pay_caution_annulation", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_caution_declaree", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_cosignataire_deces", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_creance_perte", "finances", Portee::Etablissement),
    t("ent_pay_creancier", "finances", Portee::Etablissement),
    t("ent_pay_credit", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_credit_mouvement", "finances", Portee::Etablissement).perso().export(),
    // Lot 8503 : report ou difficulté signalés par la famille, et leur réglage.
    t("ent_pay_demande", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_demande_reglage", "finances", Portee::Etablissement)
        .exc(Exception::SansHorodatage, "réglage unique par établissement"),
    t("ent_pay_dossier", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_iban_saisi", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_lot", "finances", Portee::Etablissement).neutralise(N_LOT),
    t("ent_pay_lot_ecarte", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_lot_ligne", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_lot_remboursement", "finances", Portee::Etablissement).export().neutralise(Neutralisation::Verification {
        ou: "etat IN ('valide', 'genere', 'remis')",
        pourquoi: "lots de virements sortants (remboursements) : après une restauration, un lot « genere » ou « remis » a pu être déposé à la banque avant la sauvegarde ; vérifier le portail bancaire, puis annuler le lot ou constater l'exécution, jamais le remettre une seconde fois (double virement)",
    }),
    t("ent_pay_organisme_attente", "finances", Portee::Etablissement).export(),
    t("ent_pay_plan", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_plan_echeance", "finances", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "échéance d'un plan d'apurement, datée par la proposition et la signature du plan"),
    t("ent_pay_prenotification", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_prenotification_echeance", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_quittance_annulation", "finances", Portee::Etablissement),
    t("ent_pay_recours", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_regie_nomination", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_regie_versement", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_remboursement", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_remise", "finances", Portee::Etablissement),
    t("ent_pay_rtr_enquete", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_rtransaction", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_signature_defi", "finances", Portee::Etablissement).perso(),
    t("ent_pay_signature_preuve", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_situation", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_surendettement", "finances", Portee::Etablissement).perso().export(),
    t("ent_pay_transmission_comptable", "finances", Portee::Etablissement).perso().export(),
    t("ent_per_a_facturer", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_activite", "periscolaire", Portee::Etablissement),
    t("ent_per_annonce", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_critere", "periscolaire", Portee::Etablissement),
    t("ent_per_depart", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_inscription", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_non_recupere", "periscolaire", Portee::Etablissement),
    t("ent_per_organisateur", "periscolaire", Portee::Etablissement),
    t("ent_per_ponctuel", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_presence", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_purge", "periscolaire", Portee::Etablissement),
    t("ent_per_reglage", "periscolaire", Portee::Etablissement),
    t("ent_per_reglage_attente", "vie_pratique", Portee::Etablissement),
    t("ent_per_reglage_garde", "periscolaire", Portee::Etablissement),
    t("ent_per_remise", "periscolaire", Portee::Etablissement).perso().export(),
    t("ent_per_seance", "periscolaire", Portee::Etablissement),
    t("ent_per_tirage", "periscolaire", Portee::Etablissement),
    t("ent_per_tirage_rang", "periscolaire", Portee::Etablissement).perso(),
    t("ent_perfectionnement_participant", "structure_scolaire", Portee::Etablissement).perso(),
    t("ent_perfectionnement_reunion", "structure_scolaire", Portee::Etablissement),
    t("ent_periode", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_periode_vacances", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_periodisation", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_periodisation_cible", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_personne", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_consentement", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_coordonnee", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_coordonnee_histo", "dossier_personnes", Portee::Etablissement).perso(),
    t("ent_personne_divergence_decision", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_fusion", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_fusion_contact_supprime", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_fusion_lien_supprime", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_fusion_objet", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_identifiant", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_pcs", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_plage_joignable", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_preference", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_preference_version", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_preference_version_plage", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_reserve", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_personne_version", "dossier_personnes", Portee::Etablissement).perso().export(),
    t("ent_pil_consultation", "identite_acces", Portee::Etablissement).perso(),
    t("ent_plan_classe", "cahier_textes", Portee::Etablissement).perso(),
    t("ent_plan_classe_place", "cahier_textes", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "place d'un plan de classe, réécrite en entier avec lui et datée par lui (ent_plan_classe.modifie_le)"),
    t("ent_planning_echange", "personnels", Portee::Etablissement).perso().export(),
    t("ent_planning_exception", "personnels", Portee::Etablissement).perso().export(),
    t("ent_planning_regle", "personnels", Portee::Etablissement).perso().export(),
    t("ent_plateforme_tache_passage", "conformite", Portee::Technique),
    t("ent_po_affectation", "inscriptions", Portee::Etablissement).perso(),
    t("ent_po_creneau", "inscriptions", Portee::Etablissement),
    t("ent_po_edition", "inscriptions", Portee::Etablissement),
    t("ent_po_visite", "inscriptions", Portee::Etablissement).perso(),
    t("ent_politique_securite", "identite_acces", Portee::Etablissement),
    t("ent_portail_audience", "portails", Portee::Etablissement).exc(Exception::SansHorodatage, "nombres par jour (le jour date la ligne), aucune personne"),
    t("ent_portail_disposition", "portails", Portee::Etablissement).perso(),
    t("ent_portail_journal", "portails", Portee::Etablissement).perso(),
    t("ent_portail_lien", "portails", Portee::Etablissement),
    t("ent_portail_lien_public", "portails", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille : datée par le lien"),
    t("ent_portail_modele", "portails", Portee::Etablissement),
    t("ent_portail_poste_partage", "portails", Portee::Etablissement),
    t("ent_portail_raccourci", "portails", Portee::Etablissement),
    t("ent_portail_reglage", "portails", Portee::Etablissement).perso().export(),
    t("ent_portail_reglage_etab", "portails", Portee::Etablissement),
    t("ent_portfolio_element", "espaces", Portee::Etablissement).perso().export(),
    t("ent_portfolio_proposition", "espaces", Portee::Etablissement).perso().export(),
    t("ent_postbac_boursier", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_designation", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_dispense_assiduite", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_info_crous", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_justificatif_demande", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_liste_crous", "dossier_eleve", Portee::Etablissement),
    t("ent_postbac_liste_crous_ligne", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_postbac_periodisation", "structure_scolaire", Portee::Etablissement),
    t("ent_postbac_reglage_bourse", "structure_scolaire", Portee::Etablissement),
    t("ent_postbac_sous_public", "structure_scolaire", Portee::Etablissement),
    t("ent_postbac_unite", "structure_scolaire", Portee::Etablissement),
    t("ent_postbac_unite_journal", "structure_scolaire", Portee::Etablissement),
    t("ent_poste_service", "personnels", Portee::Etablissement),
    t("ent_preference_notification", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_preference_notification_ligne", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_preinscription_verification", "inscriptions", Portee::Etablissement).perso().neutralise(N_PURGE).exc(Exception::SansRls, "jeton de vérification d'e-mail résolu avant de connaître l'établissement (lien reçu par e-mail)"),
    t("ent_prestataire", "sorties_voyages", Portee::Etablissement),
    t("ent_prestataire_adresse", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_prestataire_categorie", "sorties_voyages", Portee::Etablissement),
    t("ent_prestataire_fournisseur", "sorties_voyages", Portee::Etablissement),
    t("ent_pret", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_pret_carte", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_pret_categorie", "vie_pratique", Portee::Etablissement),
    t("ent_pret_fait", "vie_pratique", Portee::Etablissement),
    t("ent_pret_regle_nature", "vie_pratique", Portee::Etablissement),
    t("ent_pret_serie", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_pret_serie_attribution", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_prev_campagne", "vie_scolaire", Portee::Etablissement),
    t("ent_prev_designe", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_prev_entretien", "vie_scolaire", Portee::Etablissement).perso().sante(),
    t("ent_prev_enveloppe", "vie_scolaire", Portee::Etablissement),
    t("ent_prev_fait_grave", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_prev_journal", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_prev_opposition", "vie_scolaire", Portee::Etablissement).perso(),
    t("ent_prev_reglages", "vie_scolaire", Portee::Etablissement),
    t("ent_prev_seance", "vie_scolaire", Portee::Etablissement).perso(),
    // La personne mandatée reçoit sa fiche (identité, dates, droits), jamais le titulaire qui l'a demandée.
    t("ent_procuration", "vie_pratique", Portee::Etablissement)
        .perso()
        .export()
        .hors_export(&["demande_par_personne_id", "demande_par_user_id", "refus_motif"]),
    t("ent_profil_personnel", "identite_acces", Portee::CompteMultiEtablissement).perso().export(),
    t("ent_projet_eleves", "etablissement", Portee::Etablissement).perso(),
    // Socle 36, SO0 (DSOC-09) : le suivi psychologique n'entre dans aucun export de portabilité (R-SOC24).
    t("ent_psy_dossier", "sante", Portee::Etablissement).perso().sante(),
    t("ent_psy_dossier_instantane", "sante", Portee::Etablissement).perso().sante(),
    t("ent_psy_entretien", "sante", Portee::Etablissement).perso().sante(),
    t("ent_psy_rdv", "sante", Portee::Etablissement).perso().sante(),
    t("ent_pub_attente", "communication_technique", Portee::Etablissement),
    t("ent_pub_attente_cible", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_audience_critere", "communication_technique", Portee::Etablissement),
    t("ent_pub_destinataire", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_ecran", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_ecran_publication", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_image", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_image_eleve", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_journal", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_lecture", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_lot_papier", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_mandat", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_partenaire", "communication_technique", Portee::Etablissement),
    t("ent_pub_publication", "communication_technique", Portee::Etablissement),
    t("ent_pub_resume", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_resume_preference", "communication_technique", Portee::Etablissement).perso().export(),
    t("ent_pub_rubrique", "communication_technique", Portee::Etablissement),
    t("ent_pub_signalement", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_signature_mandat", "communication_technique", Portee::Etablissement),
    t("ent_pub_suspension", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_traduction", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_trame", "communication_technique", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "trames fournies par ScolIA, évoluent par migration, jamais modifiées par un établissement"),
    t("ent_pub_validation_delegation", "communication_technique", Portee::Etablissement).perso(),
    t("ent_pub_version", "communication_technique", Portee::Etablissement),
    // MB0 (DS5, F5) : la personne reçoit les métadonnées de ses appareils (plateforme, dates, état), jamais le
    // jeton ni son empreinte ; à la restauration, tous les appareils actifs sont révoqués (plus aucun envoi).
    t("ent_push_device", "communication_technique", Portee::Etablissement)
        .perso()
        .export()
        .hors_export(&["token", "token_empreinte", "web_p256dh", "web_auth"])
        .neutralise(N_PUSH_DEVICE),
    t("ent_push_outbox", "communication_technique", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("journal des envois déjà tentés (dry_run/sent/failed) : aucun état « à envoyer », rien à suspendre")),
    t("ent_rappel_personnel", "portails", Portee::Etablissement).perso().export(),
    t("ent_rate_limit", "identite_acces", Portee::Technique).neutralise(N_PURGE),
    t("ent_rdv_fait", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    // Socle 29 (lot P5) : compteur volatil de recherches (aucun texte de requête), vidé à la restauration.
    t("ent_rdv_insc", "inscriptions", Portee::Etablissement).perso(),
    t("ent_rdv_insc_creneau", "inscriptions", Portee::Etablissement),
    t("ent_rdv_insc_direction", "inscriptions", Portee::Etablissement),
    t("ent_recherche_compteur", "portails", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("ent_recuperation_passkey", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_referent_eleve", "etablissement", Portee::Etablissement).perso(),
    t("ent_regime_code", "vie_pratique", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel statique des régimes (R-IT2), jamais modifié par un établissement"),
    t("ent_regime_correspondance", "vie_pratique", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "table de correspondance des vocabulaires de régime (R-IT2), statique"),
    t("ent_reinscription_campagne", "inscriptions", Portee::Etablissement),
    t("ent_reinscription_exigence_doc", "inscriptions", Portee::Etablissement),
    t("ent_rencontre", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_rentree_information", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_rep_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_rep_classe", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_rep_eleve", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .export_si("EXISTS (SELECT 1 FROM ent_rep_campagne c WHERE c.etablissement_id = x.etablissement_id AND c.id = x.campagne_id AND c.etat = 'publiee')")
        .hors_export(&["fige"]),
    t("ent_rep_journal", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_rep_lien", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_repartition_scenario", "personnels", Portee::Etablissement).perso().export(),
    t("ent_repartition_scenario_ligne", "personnels", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne fille : datée par le scénario"),
    t("ent_repas_activite", "vie_pratique", Portee::Etablissement),
    t("ent_repas_allergene", "referentiel", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel des 14 allergènes réglementaires, évolue par migration"),
    t("ent_repas_appareil", "vie_pratique", Portee::Etablissement),
    t("ent_repas_attestation_consignes", "vie_pratique", Portee::Etablissement),
    t("ent_repas_badge", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_choix_plat", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_commande", "vie_pratique", Portee::Etablissement),
    t("ent_repas_commande_groupe", "vie_pratique", Portee::Etablissement),
    t("ent_repas_commensal", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_commensal_repas", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_consigne_lecture", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_demande_jours", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_repas_demande_remise", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_don", "vie_pratique", Portee::Etablissement),
    t("ent_repas_egalim", "vie_pratique", Portee::Etablissement),
    t("ent_repas_fin_inscription", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_formule", "vie_pratique", Portee::Etablissement),
    t("ent_repas_incident", "vie_pratique", Portee::Etablissement),
    t("ent_repas_label", "referentiel", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel des labels, évolue par migration"),
    t("ent_repas_menu", "vie_pratique", Portee::Etablissement),
    t("ent_repas_menu_ligne", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne d'un menu, figée avec la version publiée (déclencheur de gel)"),
    t("ent_repas_menu_option", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "option d'un menu, figée avec la version publiée (déclencheur de gel)"),
    t("ent_repas_menu_version", "vie_pratique", Portee::Etablissement),
    t("ent_repas_mois", "vie_pratique", Portee::Etablissement),
    t("ent_repas_mois_ligne", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_non_repas", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_repas_panier_remis", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_passage","vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_repas_pesee", "vie_pratique", Portee::Etablissement),
    t("ent_repas_plat", "vie_pratique", Portee::Etablissement),
    t("ent_repas_plat_allergene", "vie_pratique", Portee::Etablissement),
    t("ent_repas_plat_label", "vie_pratique", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (plat, label), datée par le plat"),
    t("ent_repas_plat_temoin", "vie_pratique", Portee::Etablissement),
    t("ent_repas_point_service", "vie_pratique", Portee::Etablissement),
    t("ent_repas_preference", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_prestataire","vie_pratique", Portee::Etablissement),
    t("ent_repas_prevision", "vie_pratique", Portee::Etablissement),
    t("ent_repas_rapprochement", "vie_pratique", Portee::Etablissement),
    t("ent_repas_reception_sortie", "vie_pratique", Portee::Etablissement),
    t("ent_repas_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_repas_reglage_preference", "vie_pratique", Portee::Etablissement),
    t("ent_repas_remarque", "vie_pratique", Portee::Etablissement),
    t("ent_repas_repassage","vie_pratique", Portee::Etablissement).perso(),
    t("ent_repas_reservation", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_repas_servi", "vie_pratique", Portee::Etablissement),
    t("ent_repas_signal_reglage", "vie_pratique", Portee::Etablissement),
    t("ent_repas_temperature", "vie_pratique", Portee::Etablissement),
    // Socle 28 MS5 (7950) : reprise d'un ancien logiciel par fichier tableur.
    t("ent_repf_ligne", "dossier_eleve", Portee::Etablissement).perso().export(),
    t("ent_repf_lot", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_repf_modele", "dossier_eleve", Portee::Etablissement).perso(),
    t("ent_repf_modele_colonne", "dossier_eleve", Portee::Etablissement),
    t("ent_repf_modele_valeur", "dossier_eleve", Portee::Etablissement),
    t("ent_representant_classe", "etablissement", Portee::Etablissement).perso(),
    t("ent_representant_fil", "etablissement", Portee::Etablissement).perso(),
    t("ent_representant_message", "etablissement", Portee::Etablissement).perso(),
    t("ent_representant_publication", "etablissement", Portee::Etablissement).perso(),
    t("ent_reservation", "vie_pratique", Portee::Etablissement).perso(),
    t("ent_retard", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_reunion", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_reunion_delai", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_reunion_point", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_reunion_presence", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_reunion_suite", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_revue_acces", "personnels", Portee::Etablissement).perso().export(),
    t("ent_revue_acces_constat", "personnels", Portee::Etablissement).perso().export(),
    t("ent_revue_acces_ligne", "personnels", Portee::Etablissement).perso().export(),
    // Socle 49 (paie), lot RH1a : NIR et IBAN de salarié scellés ; aucun export de portabilité tant que la double validation
    // (D-041) n'est pas livrée (RH0 : aucune donnée de paie hors de cette brique).
    t("ent_rh_accident", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_accident_service", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_acquisition_faite", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_aesh_eleve", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_affichage_controle", "paie_rh", Portee::Etablissement),
    t("ent_rh_amenagement", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_anomalie_motif", "paie_rh", Portee::Etablissement),
    t("ent_rh_avenant", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_candidat", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_cle_securite", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_compteur_mvt", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_compteur_type", "paie_rh", Portee::Etablissement),
    t("ent_rh_conges_mode", "paie_rh", Portee::Etablissement),
    t("ent_rh_contestation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_contrat", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_contrat_public_suivi", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_cumul_autorisation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_decision", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_delegation_pouvoir", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_dossier_piece", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_dpae", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_duerp_version", "paie_rh", Portee::Etablissement),
    t("ent_rh_echeance", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_embauche_lien", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_embauche_reponse", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_employeur", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_entretien", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_entretien_partie", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_epi_agent", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_epi_remise", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_etat_contestation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_etat_payeur", "paie_rh", Portee::Etablissement),
    t("ent_rh_etat_payeur_ligne", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_ferie_travaille", "paie_rh", Portee::Etablissement),
    t("ent_rh_formation_demande", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_formation_obligatoire", "paie_rh", Portee::Etablissement),
    t("ent_rh_garantie_reglage", "paie_rh", Portee::Etablissement),
    t("ent_rh_habilitation", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_heure", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_journal", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_mission_remuneration", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_payeur_externe", "paie_rh", Portee::Etablissement),
    t("ent_rh_periode", "paie_rh", Portee::Etablissement),
    t("ent_rh_periode_protegee", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_piece_attendue", "paie_rh", Portee::Etablissement),
    t("ent_rh_poste", "paie_rh", Portee::Etablissement),
    t("ent_rh_prevention_action", "paie_rh", Portee::Etablissement),
    t("ent_rh_regime_engagement", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_regime_temps", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_regle_acquisition", "paie_rh", Portee::Etablissement),
    t("ent_rh_regularisation_periode", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_remuneration", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_revue_consultations", "paie_rh", Portee::Etablissement),
    t("ent_rh_rubrique", "paie_rh", Portee::Etablissement),
    t("ent_rh_salarie", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_salarie_iban_demande", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_sst_attestation", "paie_rh", Portee::Etablissement),
    t("ent_rh_suivi_reglage", "paie_rh", Portee::Etablissement),
    t("ent_rh_titre_sejour", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_tpt", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_variable", "paie_rh", Portee::Etablissement).perso(),
    t("ent_rh_visite", "paie_rh", Portee::Etablissement).perso(),
    t("ent_role", "identite_acces", Portee::Etablissement),
    t("ent_role_attribution", "identite_acces", Portee::Etablissement).perso().export(),
    t("ent_role_droit", "identite_acces", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (rôle ↔ droit), datée par le rôle"),
    t("ent_rsv_creneau", "personnels_absences", Portee::Etablissement).perso().export().exc(Exception::SansHorodatage, "ligne d'une demande de remplacement, datée par ent_rsv_demande.cree_le"),
    t("ent_rsv_demande", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_rsv_invitation", "personnels_absences", Portee::Etablissement).perso().export().neutralise(Neutralisation::JournalSeul("liste des personnes invitées à une réunion, sans jeton ni file d'envoi : rien à suspendre")).exc(Exception::SansHorodatage, "ligne d'une demande de remplacement, datée par ent_rsv_demande.cree_le"),
    t("ent_rsv_reglage", "personnels_absences", Portee::Etablissement),
    t("ent_rsv_reponse", "personnels_absences", Portee::Etablissement).perso().export(),
    t("ent_salle", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_salle_indisponibilite", "emploi_du_temps_structure", Portee::Etablissement),
    // Socle 34, lot S1 (721) : niveaux, attestations du DPO, journal de configuration, cercle, journal des accès santé,
    // accès rouverts par l'élève majeur.
    t("ent_san_acces", "sante", Portee::Etablissement).perso().sante(),
    t("ent_san_acces_majeur", "sante", Portee::Etablissement).perso().sante(),
    t("ent_san_accident", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 34, lot S2b (6411) : appels à la famille (ajout seul).
    t("ent_san_appel_famille", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_attestation", "sante", Portee::Etablissement).perso(),
    t("ent_san_cercle_membre", "sante", Portee::Etablissement).perso(),
    // Socle 34, lot S9 (7500) : durées de conservation réglées par l'établissement.
    t("ent_san_conservation", "sante", Portee::Etablissement).perso(),
    // Socle 34, lot S2c (6412) : consignes fonctionnelles (codes, audiences, dates ; aucun texte libre).
    t("ent_san_consigne", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_consigne_audience", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 34, lot S8 (6440) : situations sanitaires, cas, évictions, exports de contacts pour l'ARS.
    t("ent_san_crise", "sante", Portee::Etablissement).perso(),
    t("ent_san_crise_cas", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_crise_contacts", "sante", Portee::Etablissement).perso(),
    // SAN-105 : lieu, horaires et téléphone de l'infirmerie (aucune donnée d'élève).
    t("ent_san_declaration", "sante", Portee::Etablissement),
    // Socle 34, lot S9 (7500) : journal des destructions (sans contenu) et pièces à effacer du magasin.
    t("ent_san_destruction", "sante", Portee::Etablissement).perso().sante(),
    t("ent_san_destruction_cible", "sante", Portee::Etablissement)
        .exc(Exception::SansHorodatage, "ligne de détail de la destruction (ajout seul), datée par son entrée au journal"),
    t("ent_san_destruction_objet", "sante", Portee::Etablissement),
    // Socle 34, lot S2a (6410) : fermetures de l'infirmerie, registre des mouvements (sans motif ni soin),
    // corrections en ajout seul, mesures de premiers secours.
    t("ent_san_eviction", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_fermeture", "sante", Portee::Etablissement).perso(),
    // Socle 34, lot S9 (7500) : gels de dossier.
    t("ent_san_gel", "sante", Portee::Etablissement).perso().sante(),
    // Socle 34, lot S4 (6415) : inaptitudes à l'EPS.
    t("ent_san_inaptitude", "sante", Portee::Etablissement).perso().sante().export(),
    // SAN-110 : réglage des avis aux familles (aucune donnée d'élève).
    t("ent_san_info_famille", "sante", Portee::Etablissement),
    // Socle 34, lot S9 (7500) : trace des dossiers de liaison préparés avec accord.
    t("ent_san_liaison", "sante", Portee::Etablissement).perso().sante(),
    t("ent_san_mouvement", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_mouvement_correction", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_mouvement_mesure", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_niveau", "sante", Portee::Etablissement),
    t("ent_san_niveau_journal", "sante", Portee::Etablissement).perso(),
    // Socle 34, lot S2b (6411) : présentations refusées et remises contrôlées (ajout seul).
    // Socle 34, lot S3a (6413) : registre des PAI v2 (métadonnées N-1), versions figées, signatures, oppositions,
    // ordonnances.
    t("ent_san_pai", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 34, lot S3b (6414) : adultes formés et reconductions provisoires.
    t("ent_san_pai_formation", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_opposition", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_ordonnance", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_reconduction", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_signature", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_version", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_pai_version_consigne", "sante", Portee::Etablissement).perso().sante(),
    t("ent_san_presentation_refusee", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 34, lot S2c (6412) : protocoles génériques (aucun élève), versions figées et validées.
    t("ent_san_protocole", "sante", Portee::Etablissement),
    t("ent_san_protocole_version", "sante", Portee::Etablissement),
    t("ent_san_remise", "sante", Portee::Etablissement).perso().sante().export(),
    // Socle 34, lot S2c (6412) : trousses (lieu, péremption, état), journal, inventaires de la trousse collective.
    // Socle 34, lot S7-min (6416) : trousses emportées en sortie, fiches hors ligne remises, clôture du volet santé.
    t("ent_san_sortie_fiche", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_sortie_pai_decision", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_sortie_secours", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_sortie_trousse", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_sortie_volet", "sante", Portee::Etablissement).perso(),
    t("ent_san_trousse", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_trousse_evenement", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_san_trousse_inventaire", "sante", Portee::Etablissement).perso(),
    t("ent_san_trousse_manque", "sante", Portee::Etablissement),
    // Socle 34, lot S6 (6441) : statut vaccinal d'admission (sans valence ni date de vaccin).
    t("ent_san_vaccination_admission", "sante", Portee::Etablissement).perso().sante().export(),
    t("ent_sante_protocole", "sante", Portee::Etablissement),
    t("ent_scrutin", "etablissement", Portee::Etablissement),
    t("ent_scrutin_candidat", "etablissement", Portee::Etablissement).perso(),
    t("ent_scrutin_resultat", "etablissement", Portee::Etablissement).perso(),
    t("ent_scrutin_saisie", "etablissement", Portee::Etablissement),
    t("ent_scrutin_tirage", "etablissement", Portee::Etablissement).perso(),
    t("ent_scrutin_voix", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "voix d'une saisie du bureau : l'horodatage est celui de la saisie (`ent_scrutin_saisie.saisi_le`), la ligne est supprimée avec elle"),
    t("ent_seance", "etablissement", Portee::Etablissement),
    t("ent_seance_contenu", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_seance_deport", "etablissement", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "déport d'un membre sur un point, daté par la séance"),
    t("ent_seance_piece", "etablissement", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_seance_point", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "point d'ordre du jour, daté par sa séance"),
    t("ent_seance_presence", "etablissement", Portee::Etablissement).perso(),
    t("ent_seance_scrutin", "etablissement", Portee::Etablissement),
    t("ent_seance_scrutin_bulletin", "etablissement", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "vote en séance : un bulletin ne porte ni date ni ordre, et le mandat seulement si le vote est public"),
    t("ent_seance_scrutin_emargement", "etablissement", Portee::Etablissement).perso(),
    t("ent_semaine", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_semaine_type_regle", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_service_enseignement", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_service_info", "periscolaire", Portee::Etablissement),
    t("ent_service_intervenant", "emploi_du_temps_structure", Portee::Etablissement).perso().export(),
    t("ent_session", "identite_acces", Portee::Technique).perso().neutralise(N_PURGE).avec_etab(),
    t("ent_signalement_assiduite", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_signalement_assiduite_detail", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_sim_ajustement", "pilotage", Portee::Etablissement),
    t("ent_sim_budget", "pilotage", Portee::Etablissement),
    t("ent_sim_matiere", "pilotage", Portee::Etablissement),
    t("ent_sim_niveau", "pilotage", Portee::Etablissement),
    t("ent_sim_scenario", "pilotage", Portee::Etablissement),
    t("ent_site", "etablissement", Portee::Etablissement),
    t("ent_sms_outbox", "communication_technique", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("journal des envois déjà tentés (dry_run/sent/failed) : aucun état « à envoyer », rien à suspendre")),
    t("ent_sortie", "sorties_voyages", Portee::Etablissement).perso().export(),
    t("ent_sortie_acompte_fournisseur", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_aide", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_appel", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_appel_etape", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_appel_etape_ligne", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_acces", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_contournement", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_contournement_evt", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_demande", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_export", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_issue", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_refus", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_argent_reglage", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_ariane", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_autorisation", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_sortie_autorisation_detail", "assiduite", Portee::Etablissement).perso().export()
        // Note interne sur la famille.
        .hors_export(&["ecart_motif"]),
    t("ent_sortie_avenant", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_avoir_propose", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bilan", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bilan_decision", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_bilan_piece", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_bilan_piece_eleve", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bordereau", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bordereau_ligne", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bordereau_reception", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_bordereau_remise", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_budget_ligne", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_budget_version", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_campagne", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_carte_assistance", "sorties_voyages", Portee::Etablissement).fichiers(Fichiers::Objet),
    t("ent_sortie_chambre", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_chambre_occupant", "sorties_voyages", Portee::Etablissement).perso().export(),
    t("ent_sortie_commande", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_conservation_regle", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_controle", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_sortie_deliberation", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_demande", "assiduite", Portee::Etablissement).perso().export(),
    t("ent_sortie_devis", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_document", "sorties_voyages", Portee::Etablissement).fichiers(Fichiers::Objet),
    t("ent_sortie_dsden_transmission", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_encadrant", "sorties_voyages", Portee::Etablissement).perso().export(),
    t("ent_sortie_envoi", "sorties_voyages", Portee::Etablissement).perso().neutralise(N_ENVOI_PRESTATAIRE),
    t("ent_sortie_etape", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_exigence", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_exigence_fait", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_facture", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_fijais_derogation", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_fijais_effacement", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_fijais_etat_civil", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_fijais_reglage", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_fijais_reglage_histo", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_fijais_suivi", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_frais_reel", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_ia_appel", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_ien_suivi", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_image_signature", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_info_famille", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_internat_retrait", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_internat_retrait_fin", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_invitation", "sorties_voyages", Portee::Etablissement).perso().neutralise(Neutralisation::JournalSeul("suivi des invitations dans l'espace famille (ouverture, décision), sans jeton ni file : l'e-mail et le push passent par ent_notification_envoi (neutralisé)")),
    t("ent_sortie_journal", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_journal_delegue", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_journal_lien", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_journal_voyage", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_natures", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_nominatif_ouverture", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_param", "assiduite", Portee::Etablissement),
    t("ent_sortie_part", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_parti", "vie_pratique", Portee::Etablissement).perso().export(),
    // « bloqué » ou « prêt » dirait à un parent ce que l'autre a répondu : l'état ne sort pas de l'extrait.
    t("ent_sortie_participant", "sorties_voyages", Portee::Etablissement).perso().export().hors_export(&["etat"]),
    t("ent_sortie_participant_fait", "sorties_voyages", Portee::Etablissement).perso().export().hors_export(&["etat_avant", "etat_apres"]),
    t("ent_sortie_piece_demandee", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_piece_depot", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_piece_jointe", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_piece_vue", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_plan", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_prefecture_ligne", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_prefecture_transmission", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_premier_degre", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_premier_degre_reglage", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_prix_fige", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_programmation", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_programmation_fait", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_public", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_publication", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_publication_photo", "sorties_voyages", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("ent_sortie_publication_photo_eleve", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_purge", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_rappel", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_reglage", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_regle_niveau", "assiduite", Portee::Etablissement),
    t("ent_sortie_regle_regime", "assiduite", Portee::Etablissement),
    t("ent_sortie_relance", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_remise", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_repas_attribution", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_repas_avis", "sorties_voyages", Portee::Etablissement).perso().neutralise(N_REPAS_AVIS),
    t("ent_sortie_repas_commande", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_repas_externe", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_repas_ligne", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_repas_sans_panier", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_repercussion", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_reponse_cle", "sorties_voyages", Portee::Etablissement).neutralise(N_REPONSE_CLE),
    t("ent_sortie_reponse_famille", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_report", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_reprise_ecart", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_reprise_participant", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_reprise_sejour", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_restriction", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_sortie_reunion", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_serie", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_serie_exclusion", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_signature", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_terrain", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_terrain_avis", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_transmission", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_sortie_transmission_champ", "sorties_voyages", Portee::Etablissement),
    t("ent_sortie_versement", "sorties_voyages", Portee::Etablissement).perso(),
    t("ent_spe_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_spe_choix", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_spe_classe", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_spe_creneau", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_spe_validation", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_sso_refus", "identite_acces", Portee::Etablissement).perso(),
    t("ent_sso_reglage", "identite_acces", Portee::Etablissement),
    t("ent_stage", "stages", Portee::Etablissement).perso(),
    t("ent_stage_abri_reglage", "stages", Portee::Etablissement).perso(),
    t("ent_stage_accident", "stages", Portee::Etablissement).perso(),
    t("ent_stage_accueil_eval", "stages", Portee::Etablissement).perso(),
    t("ent_stage_accueil_interne", "stages", Portee::Etablissement).perso(),
    t("ent_stage_activite", "stages", Portee::Etablissement).exc(Exception::SansHorodatage, "détail d'un stage, daté par ent_stage"),
    t("ent_stage_allocation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_allocation_attribution", "stages", Portee::Etablissement).perso(),
    t("ent_stage_allocation_fait", "stages", Portee::Etablissement).perso(),
    t("ent_stage_allocation_piece", "stages", Portee::Etablissement).perso(),
    t("ent_stage_aptitude", "stages", Portee::Etablissement).perso(),
    t("ent_stage_arret", "stages", Portee::Etablissement).perso(),
    t("ent_stage_attestation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_avenant", "stages", Portee::Etablissement).perso(),
    t("ent_stage_avis_accueil", "stages", Portee::Etablissement).perso(),
    t("ent_stage_bareme", "stages", Portee::Etablissement),
    t("ent_stage_candidature", "stages", Portee::Etablissement).perso(),
    t("ent_stage_contact_urgence", "stages", Portee::Etablissement).perso(),
    t("ent_stage_contestation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_convention", "stages", Portee::Etablissement).perso(),
    t("ent_stage_decompte", "stages", Portee::Etablissement).perso(),
    t("ent_stage_demarche", "stages", Portee::Etablissement).perso(),
    t("ent_stage_derogation_etab", "stages", Portee::Etablissement).perso(),
    t("ent_stage_dispositif_etab", "stages", Portee::Etablissement),
    t("ent_stage_evaluation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_evaluation_ligne", "stages", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "détail d'une évaluation, datée par ent_stage_evaluation"),
    t("ent_stage_exigence_derogation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_export", "stages", Portee::Etablissement).perso(),
    t("ent_stage_fait", "stages", Portee::Etablissement).perso(),
    t("ent_stage_gratification", "stages", Portee::Etablissement),
    t("ent_stage_habilitation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_horaire_exception", "stages", Portee::Etablissement).exc(Exception::SansHorodatage, "détail d'un stage, daté par ent_stage"),
    t("ent_stage_horaire_type", "stages", Portee::Etablissement).exc(Exception::SansHorodatage, "détail d'un stage, daté par ent_stage"),
    t("ent_stage_immersion", "stages", Portee::Etablissement).perso(),
    t("ent_stage_immersion_presence", "stages", Portee::Etablissement).perso(),
    t("ent_stage_import", "stages", Portee::Etablissement).perso(),
    t("ent_stage_jour_lycee", "stages", Portee::Etablissement).perso(),
    t("ent_stage_lien_tuteur", "stages", Portee::Etablissement).perso(),
    t("ent_stage_message", "stages", Portee::Etablissement).perso(),
    t("ent_stage_mise_a_l_abri", "stages", Portee::Etablissement).perso(),
    t("ent_stage_mobilite", "stages", Portee::Etablissement).perso(),
    t("ent_stage_mobilite_piece", "stages", Portee::Etablissement).perso(),
    t("ent_stage_note_proposee", "stages", Portee::Etablissement).perso(),
    t("ent_stage_offre", "stages", Portee::Etablissement),
    t("ent_stage_oral", "stages", Portee::Etablissement).perso(),
    t("ent_stage_parametre", "stages", Portee::Etablissement),
    t("ent_stage_periode", "stages", Portee::Etablissement),
    t("ent_stage_periode_public", "stages", Portee::Etablissement).perso(),
    t("ent_stage_rapport", "stages", Portee::Etablissement).perso(),
    t("ent_stage_reglement", "stages", Portee::Etablissement).perso(),
    t("ent_stage_relance", "stages", Portee::Etablissement).perso(),
    t("ent_stage_semaines_dues", "stages", Portee::Etablissement),
    t("ent_stage_signalement", "stages", Portee::Etablissement).perso(),
    t("ent_stage_sollicitation", "stages", Portee::Etablissement).perso(),
    t("ent_stage_visite", "stages", Portee::Etablissement).perso(),
    t("ent_structure_journal", "emploi_du_temps_structure", Portee::Etablissement).perso(),
    t("ent_structure_scenario", "emploi_du_temps_structure", Portee::Etablissement),
    t("ent_sui_acces", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_acces_majeur", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_accompagnement", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_accompagnement_demarche", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_adulte_confiance", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_cercle_membre", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_communication", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_consentement", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_conservation_duree", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_demande", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_demande_reglage", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_demande_suite", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_destruction", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_entretien", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_heritage_decision", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_mesure_connue", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_niveau", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_niveau_journal", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_opposition_eleve", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_parametre", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation_ajout", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation_escalade", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation_orientation", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation_piece", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_preoccupation_prise", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_rdv", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_reprise_destruction", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_reprise_nextjs", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_requisition", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_requisition_reponse", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_social_entretien", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_suivi", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_action", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_cloture", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_famille", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_referent", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_reunion", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_reunion_point", "sante", Portee::Etablissement).perso().sante(),
    t("ent_sui_veille_situation", "sante", Portee::Etablissement).perso().sante(),
    t("ent_surete_constat", "vie_pratique", Portee::Etablissement).perso().export(),
    t("ent_surete_exercice", "vie_pratique", Portee::Etablissement).export(),
    t("ent_systeme_identifiant", "dossier_personnes", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel global statique (codes de systèmes d'identifiants)"),
    t("ent_tarif_conso", "finances", Portee::Etablissement),
    t("ent_taux_tva", "finances", Portee::Etablissement),
    t("ent_taxe_apprentissage_habilitation", "structure_scolaire", Portee::Etablissement),
    t("ent_taxe_apprentissage_versement", "structure_scolaire", Portee::Etablissement),
    t("ent_transport_abonnement", "transports", Portee::Etablissement).perso().export(),
    t("ent_transport_adapte", "transports", Portee::Etablissement).perso().export(),
    t("ent_transport_alerte", "transports", Portee::Etablissement).perso().export(),
    t("ent_transport_arret", "transports", Portee::Etablissement),
    t("ent_transport_avis", "transports", Portee::Etablissement),
    t("ent_transport_exercice", "vie_pratique", Portee::Etablissement),
    t("ent_transport_incident", "vie_pratique", Portee::Etablissement),
    t("ent_transport_ligne", "transports", Portee::Etablissement),
    t("ent_transport_non_monte", "transports", Portee::Etablissement).perso().export(),
    t("ent_travail", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_travail_eleve", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_travail_remise", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_trv_domaine", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_trv_positionnement", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("ent_trv_responsable", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("ent_trv_seance", "evaluations_pedagogie", Portee::Etablissement),
    t("ent_urne", "etablissement", Portee::Etablissement),
    t("ent_urne_bulletin", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "secret du vote : un bulletin ne porte ni date ni ordre"),
    t("ent_urne_jeton", "etablissement", Portee::Etablissement).perso(),
    t("ent_user", "identite_acces", Portee::CompteMultiEtablissement).perso().export(),
    // Socle 33 (visio), lot VI1 (2660) : salles issues d'un contexte, sessions, participations, invités, journal, réglages.
    t("ent_vigilance_reglage", "conformite", Portee::Etablissement),
    t("ent_vigilance_vu", "conformite", Portee::Etablissement).perso(),
    // Socle 33 (visio) : VI1 à VI5 (2660, 7590 à 7593), continuité, enregistrement et capacité (7600 à 7603).
    t("ent_visio_appel", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_appel_destinataire", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_capacite", "messagerie", Portee::Etablissement),
    t("ent_visio_charte_lecture", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_distance", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_distance_cours", "messagerie", Portee::Etablissement),
    t("ent_visio_enregistrement", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_enregistrement_eleve", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_enregistrement_journal", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_invite", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_journal", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_message", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_participation", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_preference", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_presence_resume", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_reglage", "messagerie", Portee::Etablissement),
    t("ent_visio_salle", "messagerie", Portee::Etablissement),
    t("ent_visio_session", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_signalement", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_sondage", "messagerie", Portee::Etablissement),
    t("ent_visio_sondage_option", "messagerie", Portee::Etablissement),
    t("ent_visio_sondage_reponse", "messagerie", Portee::Etablissement).perso(),
    t("ent_visio_sous_groupe", "messagerie", Portee::Etablissement),
    t("ent_visio_sous_groupe_membre", "messagerie", Portee::Etablissement).perso(),
    t("ent_voeu_campagne", "personnels", Portee::Etablissement).perso().export(),
    t("ent_voeu_inscription", "inscriptions", Portee::Etablissement).perso().export(),
    t("ent_vote", "etablissement", Portee::Etablissement),
    t("ent_vs_regle_assiduite", "assiduite", Portee::Etablissement),
    t("eva_aesh_indisponibilite_port", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V11 (706) : suite humaine donnée à une alerte (nature, note interne, auteur) et journal des consultations des
    // alertes : données internes du personnel, jamais montrées à la famille (profilage, §13.8).
    t("eva_alerte_consultation", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_alerte_suite", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Suites V5 passe 4 (M2, RGPD art. 15) : n'est exportée que l'appréciation **que la famille voit**, même règle que la
    // vue `ent_note_appreciation_v` (468, M5) : validée, de type cours ou générale, et appréciations closes pour la classe de
    // l'élève (rang d'état de période ≥ 2). Validée par le professeur ne veut pas dire publiée (contre-revue, E1). Ni auteur,
    // ni dernier éditeur, ni origine (interne). `aide_ia` reste : la famille a le droit de savoir qu'un texte a été assisté.
    t("eva_appreciation", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["auteur", "modifie_par", "origine_appreciation_id"])
        .export_si("x.etat = 'validee' AND x.type IN ('cours', 'generale') AND EXISTS (SELECT 1 FROM ent_periode p WHERE p.id = x.periode_id AND p.etablissement_id = x.etablissement_id AND EXISTS (SELECT 1 FROM eva_periode_eleve_jour(x.etablissement_id, x.eleve_id, p.date_fin) pe WHERE pe.periode_id = x.periode_id AND eva_etat_rang(pe.etat) >= 2))"),
    // Socle 21, lot V6 (migration 702) : corrections de la direction après la fenêtre (motif) et remarques de relecture
    // adressées aux auteurs : internes à l'équipe, jamais remises à la famille (comme l'historique des versions).
    t("eva_appreciation_correction", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Journal en ajout seul : versions successives (brouillons, textes écartés) et éditeur de chacune : interne.
    t("eva_appreciation_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_appreciation_mot_interdit", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_appreciation_remarque", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_banque_phrase", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_bareme_item", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_coefficient_correction", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_coefficient_matiere", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_coefficient_sous_matiere", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_cohabitation", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_consultation", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V10 (705) : journal des consultations de statistiques par le personnel (qui, quelle vue, quand ; aucune valeur, aucun
    // élève) : donnée du membre du personnel, interne.
    t("eva_consultation_pilotage", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // La demande (motif, état, date de décision) est celle de la famille ; la personne qui a décidé est interne.
    // V8 (704) : la même table porte les demandes de correction des PROFESSEURS après l'arrêt (EVA-189, proposition
    // posée) : échange interne entre le professeur et la direction, jamais communiqué à la famille, donc hors de l'extrait.
    t("eva_correction_demande", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["decide_par", "version_vue", "statut_propose", "valeur_proposee", "decision_motif", "matiere_avant_m",
                       "matiere_apres_m", "generale_avant_m", "generale_apres_m", "version_ecrite", "retiree_le"])
        .export_si("x.statut_propose IS NULL")
        .tout_exportable("demande de la famille sur une note publiée : motif, état et date de décision lui ont été communiqués"),
    // Suites V5 passe 5 (F3, D-069 : on n'exporte que ce qui est communiqué à la famille). Aucune colonne ne dit qu'une
    // dispense a été notifiée à la famille (ni lecture familiale de la table dans l'ENT) : valeur par défaut PRUDENTE =
    // retirée de l'export. À rouvrir quand l'ENT notifiera la décision (colonne `communiquee_le` + `export_si`).
    t("eva_dispense_port", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Enseignement suivi ailleurs. Contre-revue du pilote (passe 5, Moyen 1) : sans cette table, une moyenne externe publiée
    // exportée n'a ni matière ni organisme (la famille la voit pourtant avec sa matière au bulletin). Exporté seulement
    // quand il porte une moyenne PUBLIÉE de statut « moyenne » et compte dans la moyenne générale (même lecture que le
    // bulletin, passe 6 Moyen 2) ; référent tiers, auteur et la colonne « compte dans la moyenne générale » restent hors export.
    t("eva_enseignement_externe", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["referent", "declare_par", "compte_moyenne_generale"])
        .export_si("EXISTS (SELECT 1 FROM eva_moyenne_externe m WHERE m.etablissement_id = x.etablissement_id AND m.enseignement_externe_id = x.id AND m.publiee_le IS NOT NULL AND m.statut = 'moyenne' AND x.compte_moyenne_generale)"),
    // V16 (709) : journal en ajout seul des évolutions d'un enseignement externe (clôture, libellé, référent tiers, motif,
    // auteur) : interne, comme les autres journaux ; l'enseignement lui-même est exporté sous condition ci-dessus.
    t("eva_enseignement_externe_journal", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_evaluation", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_evaluation_commune", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_evaluation_element", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_evaluation_historique", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_evaluation_publication_journal", "evaluations_pedagogie", Portee::Etablissement),
    // Public restreint d'une évaluation : ne sort que si l'évaluation est publiée (sinon elle révèle une évaluation non annoncée).
    t("eva_evaluation_restriction", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .export_si("EXISTS (SELECT 1 FROM eva_evaluation e WHERE e.etablissement_id = x.etablissement_id AND e.id = x.evaluation_id AND e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee'))"),
    t("eva_import_journal", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_instantane", "evaluations_pedagogie", Portee::Etablissement),
    // V8 (704) : versions des appréciations retenues par une version de l'instantané (identifiants et numéros) : interne.
    t("eva_instantane_appreciation", "evaluations_pedagogie", Portee::Etablissement),
    // Instantané d'arrêt (dérivé : moyennes figées, statistiques de classe) pris AVANT la publication du bulletin et calculé
    // sur des notes pas toutes publiées : retiré de l'export. Le bulletin figé et les notes publiées portent ce que la
    // famille a reçu ; l'assemblage de l'extrait (G3) reprendra le bulletin.
    t("eva_instantane_ligne", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Passe 3 (D-069) : rien de non publié n'est jamais exporté. Une moyenne externe ne sort que publiée ; ni auteur, ni motif.
    // Passe 6 (Moyen 2) : ALIGNÉE sur la lecture du bulletin (`evaluations_v1.rs`, moyennes externes) : la famille ne voit une
    // moyenne externe que si elle est publiée, de statut « moyenne » (valeur numérique) et rattachée à un enseignement qui
    // COMPTE dans la moyenne générale. Une ligne « en attente » ou « dispense », ou celle d'un enseignement qui ne compte pas,
    // n'apparaît pas au bulletin : elle n'a pas été remise à la famille.
    t("eva_moyenne_externe", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["saisi_par", "publiee_par", "retrait_par", "dernier_retrait_par", "motif_correction", "dernier_motif_correction"])
        .export_si("x.publiee_le IS NOT NULL AND x.statut = 'moyenne' AND EXISTS (SELECT 1 FROM eva_enseignement_externe ens WHERE ens.etablissement_id = x.etablissement_id AND ens.id = x.enseignement_externe_id AND ens.compte_moyenne_generale)"),
    // Journal en ajout seul (valeurs avant correction, motifs, auteurs, lignes non publiées) : interne, jamais exporté.
    t("eva_moyenne_externe_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Statut « en attente » / « non significative » d'une moyenne : donnée personnelle de l'élève (exportée au titre du DROIT
    // D'ACCÈS, RGPD art. 15, décision D-069 du pilote), PAS au titre d'une lecture familiale : aucune route ne le montre à la
    // famille en dehors de la moyenne. On ne l'exporte donc qu'à la condition qu'il ne révèle rien de non publié : quand les
    // appréciations de la période sont closes pour la classe de l'élève (même règle que `eva_appreciation` et la vue
    // `ent_note_periode_v`) ; avant, il révèle qu'une moyenne est en suspens. Motif interne et auteur du statut jamais exportés.
    t("eva_moyenne_statut", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["motif_interne", "par"])
        .export_si("EXISTS (SELECT 1 FROM ent_periode p WHERE p.id = x.periode_id AND p.etablissement_id = x.etablissement_id AND EXISTS (SELECT 1 FROM eva_periode_eleve_jour(x.etablissement_id, x.eleve_id, p.date_fin) pe WHERE pe.periode_id = x.periode_id AND eva_etat_rang(pe.etat) >= 2))"),
    t("eva_nature", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_periode_etat", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_periode_transition", "evaluations_pedagogie", Portee::Etablissement),
    // Convocation au rattrapage (date, lieu, modalité, échéance, état). Donnée personnelle de l'élève exportée au titre du DROIT
    // D'ACCÈS (RGPD art. 15, décision D-069 du pilote) : aucune lecture familiale de cette table n'est établie dans l'ENT, on ne
    // prétend donc pas qu'elle a été « communiquée ». Condition (passe 5, M5) : l'export ne révèle rien de non publié : seule
    // une convocation maintenue (état ≠ « annulée ») d'une évaluation PUBLIÉE sort (une évaluation non publiée n'est pas annoncée ;
    // le motif d'une convocation annulée est interne). Jamais : auteurs, motifs internes, ni le zéro attribué (une note non publiée).
    t("eva_rattrapage", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["cree_par", "modifie_par", "motif_annulation", "dernier_motif_prolongation", "zero_attribue_le", "zero_attribue_par"])
        .export_si("x.etat <> 'annule' AND EXISTS (SELECT 1 FROM eva_evaluation e WHERE e.etablissement_id = x.etablissement_id AND e.id = x.evaluation_id AND e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee'))"),
    // Autorisation de rattrapage donnée par la direction (versions successives, échéance, motif, auteur) : décision interne,
    // la famille reçoit la convocation (`eva_rattrapage`), pas l'autorisation (M5) : retirée de l'export.
    t("eva_rattrapage_autorise", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Journal en ajout seul des convocations (états successifs, dates avant/après, auteurs) : comme l'historique des
    // appréciations, interne ; la convocation en vigueur est dans `eva_rattrapage` (M4) : retiré de l'export.
    t("eva_rattrapage_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V4b (708) : inscription d'une convocation à une séance collective et constat du surveillant (« composé »,
    // « absent ») : fait interne d'organisation ; la convocation en vigueur (date, lieu) est dans `eva_rattrapage`, exportée.
    t("eva_rattrapage_inscription", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V4b (708) : séance collective de rattrapage (date, horaires, lieu, surveillant, organisateur) : aucun élève.
    t("eva_rattrapage_seance", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_reglage", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_reglage_historique", "evaluations_pedagogie", Portee::Etablissement),
    // V8 (704) : relances et rappels aux professeurs (des nombres, jamais un nom d'élève) : donnée du professeur, interne.
    t("eva_relance", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V16 (709) : trace d'une relance de l'organisme externe (canal, message envoyé au tiers, auteur) : fait interne
    // d'organisation du secrétariat, jamais remis à la famille ; la moyenne obtenue est dans `eva_moyenne_externe`.
    t("eva_relance_externe", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V8 (704) : journal des réouvertures motivées (classe, motif, durée, auteur) : décision interne de la direction.
    t("eva_reouverture", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_reprise_compte", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_reprise_execution", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_reprise_ligne", "evaluations_pedagogie", Portee::Etablissement),
    // Une note ne sort que si son évaluation est publiée (même condition que la vue `eva_resultat_publie`).
    // Résultat d'une évaluation publiée, sans les champs internes (note privée du professeur, marque « aménagé » jamais
    // imprimée à un tiers, auteur, motifs de correction) — comme la vue `eva_resultat_publie` que lit la famille.
    t("eva_resultat", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["note_privee", "amenage", "saisi_par", "motif_correction", "dernier_motif_correction", "derniere_ecriture_correction", "source", "version"])
        .export_si("EXISTS (SELECT 1 FROM eva_evaluation e WHERE e.etablissement_id = x.etablissement_id AND e.id = x.evaluation_id AND e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee'))"),
    // Résultat externe : publié, compté et non retiré (ce que lit la famille), sans auteur ni motif.
    t("eva_resultat_externe", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["saisi_par", "compte_decide_par", "compte_decide_le", "compte_motif", "publiee_par", "retiree_par", "motif_retrait"])
        .export_si("x.publiee_le IS NOT NULL AND x.compte_dans_cours_id IS NOT NULL AND x.retiree_le IS NULL"),
    // Journal en ajout seul des résultats (valeurs successives, motifs, auteurs, y compris avant publication) : interne.
    t("eva_resultat_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V3f (707) : `saisi_par` (auteur de la saisie) est interne ; `resultat_version` dit quelle version de la note le
    // détail compose.
    t("eva_resultat_item", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        .hors_export(&["saisi_par"])
        .export_si("EXISTS (SELECT 1 FROM eva_resultat r JOIN eva_evaluation e ON e.etablissement_id = r.etablissement_id AND e.id = r.evaluation_id WHERE r.etablissement_id = x.etablissement_id AND r.id = x.resultat_id AND e.publiee_le IS NOT NULL AND e.etat IN ('ouverte', 'annulee'))"),
    // Demande de revue de la famille et réponse qui lui a été faite (`reponse` n'existe que si l'état est « repondue »).
    t("eva_revision_demande", "evaluations_pedagogie", Portee::Etablissement).perso().export()
        // V7 (703) : rôle du demandeur et instant du retrait communiqués ; l'auteur de la réponse est interne (comme
        // `decide_par` de `eva_correction_demande`).
        .hors_export(&["repondue_par"])
        .tout_exportable("message de la famille et réponse qui lui a été adressée ; seul l'auteur de la réponse reste interne"),
    // V4b (708) : sujet déposé par le professeur (objet hors base) : document pédagogique, pas une donnée de l'élève.
    t("eva_sujet", "evaluations_pedagogie", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    // V4b (708) : élèves destinataires d'un sujet adapté : révèle un aménagement (donnée d'accompagnement), interne.
    t("eva_sujet_eleve", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // V4b (708) : sujet partagé avec l'AESH d'un élève : donnée d'accompagnement, interne.
    t("eva_sujet_partage", "evaluations_pedagogie", Portee::Etablissement).perso(),
    // Socle 21, lot V14 (migration 701) : bulletins du logiciel tiers (dépôt, rapprochement, distribution), destinataires
    // figés, journaux en ajout seul, exports d'assiduité, bandeau « où sont les notes ». Le PDF est au magasin d'objets
    // (`storage_key` + empreinte) ; neutralisation à la restauration : aucune (un bulletin distribué l'a bien été).
    t("eva_tiers_bulletin", "evaluations_pedagogie", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("eva_tiers_destinataire", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_tiers_export", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_tiers_journal", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_tiers_lot", "evaluations_pedagogie", Portee::Etablissement),
    // V15 (717) : secrétariat des bulletins. Les bulletins eux-mêmes (`ent_bulletin`) portent ce que la famille a reçu et
    // sont dans l'extrait ; ces tables sont des journaux internes de production et d'envoi (codes, nombres, empreintes).
    t("eva_v15_archive_recherche", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_controle", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_v15_controle_ligne", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_destinataire", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_duplicata", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_lot", "evaluations_pedagogie", Portee::Etablissement).fichiers(Fichiers::Objet),
    t("eva_v15_lot_piece", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_ouverture", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_programmation", "evaluations_pedagogie", Portee::Etablissement),
    t("eva_v15_registre", "evaluations_pedagogie", Portee::Etablissement).fichiers(Fichiers::Objet),
    t("eva_v15_registre_piece", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_relance", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_remise", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("eva_v15_transfert", "evaluations_pedagogie", Portee::Etablissement).perso().fichiers(Fichiers::Objet),
    t("lsl_appreciation_annuelle", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    // Versions de rédaction : la version courante est exportée.
    t("lsl_appreciation_historique", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("lsl_demande_explication", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("lsl_engagement", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("lsl_visa", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("mes_activation_fermee", "plateforme", Portee::Etablissement).perso(),
    t("mes_aide_suivi", "plateforme", Portee::Etablissement).perso(),
    t("mes_alerte_service", "plateforme", Portee::Etablissement).perso(),
    t("mes_etape", "plateforme", Portee::Etablissement),
    t("mes_guichet", "plateforme", Portee::Etablissement).perso(),
    t("mes_journal", "plateforme", Portee::Etablissement),
    t("mes_lettre_activation", "plateforme", Portee::Etablissement).perso(),
    t("mes_module", "plateforme", Portee::Etablissement),
    t("mes_porte", "plateforme", Portee::Etablissement),
    t("mes_prerequis_etat", "plateforme", Portee::Etablissement),
    t("mes_reglage", "plateforme", Portee::Etablissement),
    t("mes_relance", "plateforme", Portee::Etablissement).perso(),
    t("mes_retour", "portails", Portee::Etablissement).perso().export(),
    t("mes_seance_activation", "plateforme", Portee::Etablissement),
    t("mes_test_avis", "plateforme", Portee::Etablissement),
    t("orn_appel", "evaluations_pedagogie", Portee::Etablissement).export().perso().hors_export(&["motif_famille"]),
    t("orn_appel_piece", "evaluations_pedagogie", Portee::Etablissement).perso().export(),
    t("orn_avis", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_campagne", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_campagne_destination", "evaluations_pedagogie", Portee::Etablissement).exc(Exception::SansHorodatage, "table de liaison (campagne, destination), figée avec la structure de la campagne"),
    t("orn_campagne_transition", "evaluations_pedagogie", Portee::Etablissement),
    // Membres de la commission d'appel : des tiers, pas l'élève.
    t("orn_commission_consultation", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_commission_membre", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("orn_confirmation", "evaluations_pedagogie", Portee::Etablissement).export().perso().hors_export(&["motif"]),
    t("orn_decision", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    // Défi de passkey d'un responsable, à usage unique, sans eleve_id.
    t("orn_defi", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("orn_depot", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_destination", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_entretien", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_etape", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_fiche", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_information", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    // Lien personnel d'un responsable (codes et échéances) : état technique du responsable, sans eleve_id.
    t("orn_lien", "evaluations_pedagogie", Portee::Etablissement).perso(),
    t("orn_notification", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_question", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_question_choix", "evaluations_pedagogie", Portee::Etablissement),
    t("orn_redoublement", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_reponse_decision", "evaluations_pedagogie", Portee::Etablissement).export().perso().hors_export(&["motif"]),
    t("orn_reponse_question", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("orn_voeu", "evaluations_pedagogie", Portee::Etablissement).export().perso(),
    t("pil_a_recalculer", "etablissement", Portee::Etablissement).neutralise(N_PURGE),
    t("pil_abonnement_resume", "identite_acces", Portee::Etablissement).perso(),
    t("pil_activite_activation", "etablissement", Portee::Etablissement),
    t("pil_attestation_personnel", "identite_acces", Portee::Etablissement).perso(),
    t("pil_calcul", "etablissement", Portee::Etablissement).neutralise(N_PURGE),
    t("pil_commentaire", "identite_acces", Portee::Etablissement).perso(),
    t("pil_concordance_ecart", "etablissement", Portee::Etablissement),
    t("pil_concordance_lot", "identite_acces", Portee::Etablissement).perso(),
    t("pil_destinataire", "identite_acces", Portee::Etablissement),
    t("pil_enquete_campagne", "etablissement", Portee::Etablissement),
    t("pil_enquete_ligne", "etablissement", Portee::Etablissement),
    t("pil_epingle", "identite_acces", Portee::Etablissement).perso(),
    t("pil_export", "identite_acces", Portee::Etablissement).perso(),
    t("pil_instantane", "identite_acces", Portee::Etablissement).perso(),
    t("pil_instantane_valeur", "identite_acces", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne d'un instantané figé : l'horodatage est celui de l'instantané (`fige_le`)"),
    t("pil_modalite", "etablissement", Portee::Etablissement),
    t("pil_objectif", "etablissement", Portee::Etablissement),
    t("pil_parametre_indicateur", "etablissement", Portee::Etablissement),
    t("pil_parametre_journal", "identite_acces", Portee::Etablissement).perso(),
    t("pil_periode", "etablissement", Portee::Etablissement),
    t("pil_publication", "identite_acces", Portee::Etablissement).perso(),
    t("pil_publication_ligne", "etablissement", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne d'une publication figée : l'horodatage est celui de la publication"),
    t("pil_rapport", "etablissement", Portee::Etablissement),
    t("pil_rapport_chiffre", "etablissement", Portee::Etablissement),
    t("pil_rapport_erratum", "identite_acces", Portee::Etablissement).perso(),
    t("pil_rapport_section", "etablissement", Portee::Etablissement),
    t("pil_signalement", "identite_acces", Portee::Etablissement).perso(),
    t("pil_tableau_modele", "etablissement", Portee::Etablissement),
    t("pil_tableau_modele_tuile", "etablissement", Portee::Etablissement),
    t("pil_valeur", "identite_acces", Portee::Etablissement).perso().neutralise(N_PURGE),
    t("pil_valeur_externe", "identite_acces", Portee::Etablissement).perso(),
    t("pil_vigie", "etablissement", Portee::Etablissement),
    t("pil_vigie_declenchement", "identite_acces", Portee::Etablissement).perso(),
    // Socle 28, lot MS1a : tables de la plateforme (aucune donnée de la vie scolaire, jamais lues par un utilisateur
    // d'établissement ; l'opérateur ne voit que le contrat et l'identité, D-013).
    t("plt_etablissement_contrat", "plateforme", Portee::Technique).avec_etab(),
    t("plt_etablissement_organisme", "plateforme", Portee::Technique).avec_etab(),
    t("plt_exercice_pra", "plateforme", Portee::Technique),
    t("plt_facture_abonnement", "plateforme", Portee::Technique).avec_etab(),
    t("plt_incident", "plateforme", Portee::Technique),
    t("plt_incident_etab", "plateforme", Portee::Technique).avec_etab().exc(Exception::SansHorodatage, "table de liaison (incident, établissement), figée avec l'ouverture de l'incident"),
    t("plt_incident_point", "plateforme", Portee::Technique),
    t("plt_maintenance", "plateforme", Portee::Technique),
    t("plt_operateur", "plateforme", Portee::Technique),
    t("ref_adresse_ban", "referentiel", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel public rechargé en bloc depuis sa source officielle"),
    t("ref_asd_nature_motif", "assiduite", Portee::ReferentielGlobal),
    t("ref_asd_profil_academique", "assiduite", Portee::ReferentielGlobal),
    t("ref_asd_profil_niveau", "assiduite", Portee::ReferentielGlobal),
    t("ref_calendrier_officiel", "referentiel", Portee::ReferentielGlobal),
    t("ref_cmp_attestation_type", "evaluations_pedagogie", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue national fourni par ScolIA (arrêté du 31/12/2015, art. 7), évolue par migration, jamais modifié par un établissement"),
    t("ref_cmp_composante", "evaluations_pedagogie", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "les 8 composantes du socle (D. 311-7), évoluent par migration, jamais modifiées par un établissement"),
    t("ref_cmp_echelle", "evaluations_pedagogie", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "échelles nationales de positionnement, évoluent par migration, jamais modifiées par un établissement"),
    t("ref_cmp_echelle_niveau", "evaluations_pedagogie", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "niveaux des échelles nationales, évoluent par migration, jamais modifiés par un établissement"),
    t("ref_cmp_version", "evaluations_pedagogie", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "versions du référentiel national, évoluent par migration, jamais modifiées par un établissement"),
    t("ref_cog_commune", "referentiel", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel public rechargé en bloc depuis sa source officielle"),
    t("ref_cog_pays", "referentiel", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "référentiel public rechargé en bloc depuis sa source officielle"),
    t("ref_instance_college", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "collèges des types d'instances, évoluent par migration, jamais modifiés par un établissement"),
    t("ref_instance_regle", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "règles de séance des types d'instances (quorum, délais), évoluent par migration, jamais modifiées par un établissement"),
    t("ref_instance_type", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "types d'instances par régime, avec source citée, évoluent par migration, jamais modifiés par un établissement"),
    t("ref_pil_axe", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : axes, évolue par migration, jamais modifié par un établissement"),
    t("ref_pil_croisement_interdit", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : croisements interdits, évolue par migration"),
    t("ref_pil_domaine", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : domaines, évolue par migration"),
    t("ref_pil_indicateur", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : indicateurs, évolue par migration"),
    t("ref_pil_indicateur_axe", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : axes autorisés par version, évolue par migration"),
    t("ref_pil_indicateur_version", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "catalogue de pilotage (socle 47) : versions de définition, évolue par migration"),
    t("ref_scrutin_mode", "etablissement", Portee::ReferentielGlobal).exc(Exception::SansHorodatage, "modes de scrutin nationaux, évoluent par migration, jamais modifiés par un établissement"),
    t("ref_stage_bareme", "stages", Portee::ReferentielGlobal),
    t("ref_stage_dispositif", "stages", Portee::ReferentielGlobal),
    t("ref_stage_gratification", "stages", Portee::ReferentielGlobal),
    t("ref_version", "referentiel", Portee::ReferentielGlobal),
    // Socle 28, lots R2 et R3 : pilotage de la reprise et file de rapprochement (preuve : conservation « mes.reprise », durée à décider).
    // Les résumés minimisés de la file sont mis à NULL à la purge de la zone (MSE-179).
    t("rep_correspondance", "mise_en_service", Portee::Etablissement),
    t("rep_decision", "mise_en_service", Portee::Etablissement).perso(),
    t("rep_decision_raison", "mise_en_service", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille de `rep_decision` (la date de la décision y est portée)"),
    // Socle 28, lot MS7 : le tableau déposé n'est pas gardé ; restent la mesure et les écarts (effacés après deux ans).
    t("rep_doublon_depot", "mise_en_service", Portee::Etablissement),
    t("rep_doublon_ecart", "mise_en_service", Portee::Etablissement).perso(),
    t("rep_execution", "mise_en_service", Portee::Etablissement),
    t("rep_execution_a_decider", "mise_en_service", Portee::Etablissement),
    t("rep_execution_compte", "mise_en_service", Portee::Etablissement),
    t("rep_proposition", "mise_en_service", Portee::Etablissement).perso(),
    t("rep_proposition_candidat", "mise_en_service", Portee::Etablissement).perso().exc(Exception::SansHorodatage, "ligne fille de `rep_proposition` (la date de la proposition y est portée)"),
    t("rep_proposition_raison", "mise_en_service", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille de `rep_proposition` (la date de la proposition y est portée)"),
    t("rep_refus", "mise_en_service", Portee::Etablissement),
    t("rep_synonyme", "mise_en_service", Portee::Etablissement),
    // Socle 27, palier G9 (migration 715) : AIPD, questionnaire, revue annuelle. Aucune neutralisation à la
    // restauration (déclarations et constats datés, rien n'est envoyé). Le compte qui rédige ou valide est une
    // donnée personnelle (personnel de l'établissement).
    t("rgp_aipd", "conformite", Portee::Etablissement).perso(),
    t("rgp_aipd_critere", "conformite", Portee::Etablissement),
    t("rgp_aipd_traitement", "conformite", Portee::Etablissement).perso(),
    // Socle 27, lot G3a (migration 2544) : guichet des demandes de droits. Catégorie de conservation
    // `rgpd.demande` (clôture + 60 mois, `conservation.rs`). Neutralisation à la restauration : AUCUNE —
    // une demande restaurée est vraie (elle a bien été reçue) et son délai légal court depuis sa réception ;
    // rien n'est à « re-envoyer » (l'accusé de réception part par la file du socle 8, qui a sa propre
    // neutralisation). La pièce d'identité n'est pas en base : seule sa référence au coffre (socle 7) l'est.
    t("rgp_cloture", "conformite", Portee::Etablissement).perso(),
    t("rgp_cloture_element", "conformite", Portee::Etablissement).perso(),
    t("rgp_cloture_refus", "conformite", Portee::Etablissement).perso(),
    t("rgp_cloture_section", "conformite", Portee::Etablissement).perso(),
    t("rgp_defi", "conformite", Portee::Etablissement).perso(),
    t("rgp_demande", "conformite", Portee::Etablissement).perso(),
    // Compteur de numéros : aucune donnée personnelle, un entier par année.
    t("rgp_demande_compteur", "conformite", Portee::Etablissement),
    t("rgp_demande_droit", "conformite", Portee::Etablissement).perso(),
    t("rgp_demande_identite", "conformite", Portee::Etablissement)
        .perso()
        .fichiers(Fichiers::Reference),
    t("rgp_demande_journal", "conformite", Portee::Etablissement).perso(),
    // Palier G3b + G4, lot 1 (migration 2545). Le contenu d'un extrait n'est JAMAIS en base : `rgp_extrait*` ne garde
    // que la structure, les empreintes et les décisions humaines. Neutralisation : aucune (rien à ré-émettre ; une
    // demande restaurée est vraie, un extrait reste reconstruit à la demande).
    t("rgp_demande_sujet", "conformite", Portee::Etablissement).perso(),
    t("rgp_destinataire_externe", "conformite", Portee::Etablissement),
    t("rgp_document", "conformite", Portee::Etablissement),
    t("rgp_ecart", "conformite", Portee::Etablissement),
    t("rgp_extrait", "conformite", Portee::Etablissement).perso(),
    t("rgp_extrait_fichier", "conformite", Portee::Etablissement).perso(),
    t("rgp_extrait_masquage", "conformite", Portee::Etablissement).perso(),
    t("rgp_extrait_section", "conformite", Portee::Etablissement).perso(),
    t("rgp_gouvernance", "conformite", Portee::Etablissement).perso(),
    t("rgp_mention", "conformite", Portee::Etablissement),
    t("rgp_questionnaire_reponse", "conformite", Portee::Etablissement).perso(),
    t("rgp_redirection", "conformite", Portee::Etablissement).perso(),
    t("rgp_registre_journal", "conformite", Portee::Etablissement).perso(),
    // Réglages RGPD de l'établissement : valeurs numériques, aucune donnée personnelle ; leur journal garde seulement qui a changé quoi.
    t("rgp_reglage", "conformite", Portee::Etablissement),
    t("rgp_reglage_journal", "conformite", Portee::Etablissement).perso(),
    t("rgp_remise", "conformite", Portee::Etablissement).perso(),
    t("rgp_revue_annuelle", "conformite", Portee::Etablissement).perso(),
    t("rgp_revue_annuelle_point", "conformite", Portee::Etablissement),
    t("rgp_soustraitant", "conformite", Portee::Technique),
    t("rgp_soustraitant_annonce", "conformite", Portee::Technique),
    t("rgp_soustraitant_donnee", "conformite", Portee::Technique).exc(Exception::SansHorodatage, "table de liaison de plateforme (clé composite) : l'horodatage est porté par `rgp_soustraitant`"),
    t("rgp_soustraitant_local", "conformite", Portee::Etablissement),
    t("rgp_soustraitant_objection", "conformite", Portee::Etablissement).perso(),
    t("rgp_telechargement", "conformite", Portee::Etablissement).perso(),
    t("rgp_traitement", "conformite", Portee::Etablissement),
    t("rgp_traitement_version", "conformite", Portee::Etablissement).perso(),
    // Socle 27, palier G5 (migration 2547) : registre des violations. Catégorie `rgpd.violation` (clôture + 60 mois).
    // Neutralisation à la restauration : AUCUNE — une violation restaurée est vraie (elle a bien eu lieu) et son horloge
    // court depuis la prise de connaissance ; les alertes partent par la file du socle 8, qui a sa propre neutralisation.
    t("rgp_violation", "conformite", Portee::Etablissement).perso(),
    t("rgp_violation_categorie", "conformite", Portee::Etablissement),
    // Compteur de numéros : aucune donnée personnelle, un entier par année.
    t("rgp_violation_compteur", "conformite", Portee::Etablissement),
    t("rgp_violation_etape", "conformite", Portee::Etablissement).perso(),
    t("rgp_violation_mesure", "conformite", Portee::Etablissement).perso(),
    t("rgp_violation_notification", "conformite", Portee::Etablissement).perso(),
    t("rgp_violation_personne", "conformite", Portee::Etablissement).perso(),
    // Violation de plateforme : déclarée par l'éditeur, sans établissement ni donnée d'un établissement (P).
    t("rgp_violation_plateforme", "conformite", Portee::Technique),
    t("rgp_violation_plateforme_etab", "conformite", Portee::Etablissement),
    // Socle 28, lot MS8 : support de l'éditeur. Effacé trois ans après la clôture de la demande.
    t("sup_autorisation", "plateforme", Portee::Etablissement).perso(),
    t("sup_autorisation_domaine", "plateforme", Portee::Etablissement).exc(Exception::SansHorodatage, "ligne fille de `sup_autorisation` (la date de la demande y est portée)"),
    t("sup_consultation", "plateforme", Portee::Etablissement),
    t("sup_demande", "plateforme", Portee::Etablissement).perso(),
    t("sup_message", "plateforme", Portee::Etablissement).perso(),
    t("sup_urgence", "plateforme", Portee::Etablissement),
];

/// Classement d'une table par nom.
pub fn classer(nom: &str) -> Option<&'static ClasseTable> {
    REGISTRE.iter().find(|c| c.nom == nom)
}

/// Périmètre d'une neutralisation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerimetreNeutralisation {
    /// Toute la base (restauration globale).
    Tout,
    /// Un seul établissement (restauration d'un établissement dans un bac).
    /// Les tables sans `etablissement_id` sont ignorées.
    Etablissement(Uuid),
}

/// Résultat pour une table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneNeutralisation {
    pub table: &'static str,
    /// `purge`, `suspendu`, `journal_seul`, `a_verifier`, `ignore_hors_perimetre`.
    pub action: &'static str,
    /// Lignes modifiées / supprimées (`purge`, `suspendu`).
    pub lignes: u64,
    /// Lignes à revoir à la main (`a_verifier`).
    pub a_verifier: i64,
    pub note: &'static str,
}

/// Rapport complet, une ligne par table classée comme file / effet de bord.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RapportNeutralisation {
    pub tables: Vec<LigneNeutralisation>,
}

impl RapportNeutralisation {
    /// Total des lignes suspendues ou supprimées.
    pub fn total_neutralise(&self) -> u64 {
        self.tables.iter().map(|l| l.lignes).sum()
    }
    /// Lignes à revoir à la main (SEPA…).
    pub fn total_a_verifier(&self) -> i64 {
        self.tables.iter().map(|l| l.a_verifier).sum()
    }
}

fn citer(id: &str) -> String {
    format!("\"{}\"", id.replace('"', "\"\""))
}

/// **Suspend toutes les files d'envoi classées** sur une base restaurée (E9,
/// erreur F-014 : une restauration naïve renverrait des messages aux familles).
///
/// À appeler par la procédure de restauration **avant** de démarrer le
/// distributeur, les passerelles courriel / SMS / push et tout planificateur.
/// À exécuter dans une transaction de l'appelant (`conn`) ; idempotente : une
/// seconde exécution ne trouve plus rien à suspendre. Rien n'est supprimé sauf
/// les états éphémères (sessions, défis, codes) : les envois suspendus restent
/// en base, en statut explicite, et un humain peut les rejouer
/// (`rejouer_echec`, nouvelle invitation…).
///
/// Les écarts de schéma (une table du registre absente de la base) sont des
/// erreurs : on ne neutralise pas « à moitié » sans le dire.
pub async fn neutraliser_files_restauration(
    conn: &mut PgConnection,
    perimetre: PerimetreNeutralisation,
) -> Result<RapportNeutralisation, sqlx::Error> {
    let mut rapport = RapportNeutralisation::default();
    for c in REGISTRE.iter().filter(|c| c.est_file_envoi()) {
        let nom = citer(c.nom);
        let filtre = match perimetre {
            PerimetreNeutralisation::Tout => String::new(),
            PerimetreNeutralisation::Etablissement(_) if c.colonne_etablissement => {
                " AND etablissement_id = $1".to_string()
            }
            PerimetreNeutralisation::Etablissement(_) => {
                rapport.tables.push(LigneNeutralisation {
                    table: c.nom,
                    action: "ignore_hors_perimetre",
                    lignes: 0,
                    a_verifier: 0,
                    note: "table sans etablissement_id : hors d'une restauration d'établissement",
                });
                continue;
            }
        };
        let id = match perimetre {
            PerimetreNeutralisation::Etablissement(id) => Some(id),
            PerimetreNeutralisation::Tout => None,
        };
        match c.neutralisation {
            Neutralisation::Aucune => {}
            Neutralisation::JournalSeul(raison) => rapport.tables.push(LigneNeutralisation {
                table: c.nom,
                action: "journal_seul",
                lignes: 0,
                a_verifier: 0,
                note: raison,
            }),
            Neutralisation::Purge => {
                let sql = format!("DELETE FROM {nom} WHERE true{filtre}");
                let mut q = sqlx::query(&sql);
                if let Some(id) = id {
                    q = q.bind(id);
                }
                let n = q.execute(&mut *conn).await?.rows_affected();
                rapport.tables.push(LigneNeutralisation {
                    table: c.nom,
                    action: "purge",
                    lignes: n,
                    a_verifier: 0,
                    note: "état éphémère : jamais réintégré",
                });
            }
            Neutralisation::Maj { set, ou } => {
                let sql = format!("UPDATE {nom} SET {set} WHERE ({ou}){filtre}");
                let mut q = sqlx::query(&sql);
                if let Some(id) = id {
                    q = q.bind(id);
                }
                let n = q.execute(&mut *conn).await?.rows_affected();
                rapport.tables.push(LigneNeutralisation {
                    table: c.nom,
                    action: "suspendu",
                    lignes: n,
                    a_verifier: 0,
                    note: "éléments en attente suspendus, non supprimés",
                });
            }
            Neutralisation::Verification { ou, pourquoi } => {
                let sql = format!("SELECT count(*) AS n FROM {nom} WHERE ({ou}){filtre}");
                let mut q = sqlx::query(&sql);
                if let Some(id) = id {
                    q = q.bind(id);
                }
                let n: i64 = q.fetch_one(&mut *conn).await?.get("n");
                rapport.tables.push(LigneNeutralisation {
                    table: c.nom,
                    action: "a_verifier",
                    lignes: 0,
                    a_verifier: n,
                    note: pourquoi,
                });
            }
        }
    }
    Ok(rapport)
}

/// Tables du domaine « évaluations » : `eva_*`, `ent_eva_*` et, depuis la passe 6, les anciennes tables `ent_note_*` et
/// `ent_devoir_*` (contre-revue du pilote, M-B).
#[cfg(any(test, feature = "test-support"))]
pub fn est_table_evaluation(nom: &str) -> bool {
    nom.starts_with("eva_") || nom.starts_with("ent_eva_") || nom.starts_with("ent_note_") || nom.starts_with("ent_devoir_")
}

/// Une justification écrite n'est pas une simple longueur : elle doit dire QUI a reçu ou rédigé ce que la table contient
/// (famille, élève, personne…) et compter au moins quatre mots (suites V5 passe 6, Faible 7).
#[cfg(any(test, feature = "test-support"))]
pub fn justification_valable(raison: &str) -> bool {
    let r = raison.trim().to_lowercase();
    let qui = [
        "famille",
        "élève",
        "eleve",
        "personne",
        "demandeur",
        "parent",
    ];
    r.len() >= 20 && r.split_whitespace().count() >= 4 && qui.iter().any(|m| r.contains(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn registre_trie_sans_doublon() {
        let noms: Vec<&str> = REGISTRE.iter().map(|c| c.nom).collect();
        let mut tries = noms.clone();
        tries.sort_unstable();
        tries.dedup();
        assert_eq!(noms, tries, "registre : ordre alphabétique et noms uniques");
    }

    /// Tables d'évaluation exportées sans `export_si`, sans `hors_export`, sans mention « tout exportable » justifiée ni
    /// déclaration « hors extrait par élève » (suites V5 passe 4, M2) : leur export serait un oubli, jamais un choix.
    fn eva_exportees_sans_declaration(registre: &[ClasseTable]) -> Vec<&'static str> {
        registre
            .iter()
            .filter(|c| est_table_evaluation(c.nom))
            .filter(|c| c.export_portabilite)
            .filter(|c| {
                c.export_si.is_none()
                    && c.colonnes_hors_export.is_empty()
                    && c.hors_export_par_eleve
                        .is_none_or(|r| !justification_valable(r))
                    && c.export_integral.is_none_or(|r| !justification_valable(r))
            })
            .map(|c| c.nom)
            .collect()
    }

    #[test]
    fn toute_table_eva_exportee_est_declaree() {
        assert_eq!(
            eva_exportees_sans_declaration(REGISTRE),
            Vec::<&str>::new(),
            "table d'évaluation exportée sans export_si, hors_export ni « tout exportable » justifié"
        );
        // Une mention vide ne vaut pas justification.
        for c in REGISTRE.iter().filter(|c| c.export_integral.is_some()) {
            assert!(c.export_portabilite, "{} : « tout exportable » sur une table non exportée", c.nom);
        }
    }

    /// Test négatif : une table `eva_*` ajoutée à l'export sans déclaration est vue (et une raison vide ne suffit pas).
    #[test]
    fn une_table_eva_exportee_sans_declaration_est_vue() {
        let nue = t("eva_nouvelle_table", "evaluations_pedagogie", Portee::Etablissement).perso().export();
        let vide = t("eva_autre_table", "evaluations_pedagogie", Portee::Etablissement).perso().export().tout_exportable(" ");
        let ok = t("eva_table_ok", "evaluations_pedagogie", Portee::Etablissement)
            .perso()
            .export()
            .tout_exportable("chaque ligne et chaque colonne a été remise à la famille");
        let non_exportee = t("eva_interne", "evaluations_pedagogie", Portee::Etablissement).perso();
        let hors_domaine = t("ent_autre", "evaluations_pedagogie", Portee::Etablissement).perso().export();
        assert_eq!(
            eva_exportees_sans_declaration(&[nue, vide, ok, non_exportee, hors_domaine]),
            vec!["eva_nouvelle_table", "eva_autre_table"]
        );
    }

    /// Une colonne qui porte un ÉTAT (cycle de vie, publication, retrait, décision) : une ligne n'a de sens pour la famille que
    /// dans certains états (suites V5 passe 5, M1).
    fn est_colonne_d_etat(colonne: &str) -> bool {
        colonne.starts_with("etat")
            || colonne.starts_with("statut")
            || [
                "publi",
                "retir",
                "retrait",
                "annul",
                "clotur",
                "supprim",
                "archiv",
                "decide_le",
                "valide_le",
            ]
            .iter()
            .any(|m| colonne.contains(m))
    }

    /// Tables d'évaluation exportées, **à état**, sans `export_si` ni « tout exportable » justifié : `hors_export` (qui ne
    /// retire que des colonnes) ne dit rien des lignes qui ne doivent pas sortir (brouillon, non publié, annulé).
    fn eva_a_etat_sans_decision(registre: &[ClasseTable], colonnes: &BTreeMap<String, Vec<String>>) -> Vec<&'static str> {
        registre
            .iter()
            .filter(|c| est_table_evaluation(c.nom))
            .filter(|c| c.export_portabilite)
            .filter(|c| c.hors_export_par_eleve.is_none())
            .filter(|c| {
                colonnes
                    .get(c.nom)
                    .is_some_and(|cols| cols.iter().any(|x| est_colonne_d_etat(x)))
            })
            .filter(|c| {
                c.export_si.is_none() && c.export_integral.is_none_or(|r| !justification_valable(r))
            })
            .map(|c| c.nom)
            .collect()
    }

    /// Colonnes de chaque table publique de la base : « hors extrait par élève » sert aussi hors évaluation (corrigés C10).
    async fn colonnes_des_tables(pool: &sqlx::PgPool) -> BTreeMap<String, Vec<String>> {
        let lignes: Vec<(String, String)> = sqlx::query_as(
            r"SELECT table_name::text, column_name::text FROM information_schema.columns
              WHERE table_schema = 'public'",
        )
        .fetch_all(pool)
        .await
        .expect("colonnes");
        let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (t, c) in lignes {
            m.entry(t).or_default().push(c);
        }
        m
    }

    /// M1 : `hors_export` seul n'est pas une décision pour une table à état. Échec franc, avec la liste.
    #[tokio::test]
    async fn toute_table_eva_a_etat_exportee_a_une_condition_ou_une_justification() {
        let Some(pool) = base().await else {
            return eprintln!("SAUT : ENT_DATABASE_URL absente, la garde M1 (tables à état exportées) n'a PAS été exécutée");
        };
        let colonnes = colonnes_des_tables(&pool).await;
        // La garde ne doit pas être aveugle : les tables d'état connues sont bien vues comme telles.
        for connue in [
            "eva_rattrapage",
            "eva_moyenne_statut",
            "eva_appreciation",
            "eva_moyenne_externe",
            "ent_note_archive",
        ] {
            assert!(
                colonnes.get(connue).is_some_and(|cols| cols.iter().any(|x| est_colonne_d_etat(x))),
                "{connue} doit être reconnue comme table à état"
            );
        }
        assert_eq!(
            eva_a_etat_sans_decision(REGISTRE, &colonnes),
            Vec::<&str>::new(),
            "table d'évaluation à état exportée sans export_si ni « tout exportable » justifié (hors_export seul ne suffit pas)"
        );
    }

    /// Négatif de M1 : `hors_export` seul sur une table à état est vu ; `export_si` ou une raison écrite VALABLE suffit (une
    /// simple longueur ne suffit pas : passe 6, Faible 7) ; une table sans colonne d'état n'est pas concernée ; une table
    /// `ent_note_*` est suivie comme une table `eva_*` ; une table hors extrait par élève n'est pas concernée.
    #[test]
    fn hors_export_seul_sur_une_table_a_etat_est_vu() {
        let seul = t("eva_a", "evaluations_pedagogie", Portee::Etablissement).perso().export().hors_export(&["par"]);
        let cond = t("eva_b", "evaluations_pedagogie", Portee::Etablissement).perso().export().hors_export(&["par"]).export_si("x.etat = 'ok'");
        let raison = t("eva_c", "evaluations_pedagogie", Portee::Etablissement)
            .perso()
            .export()
            .tout_exportable("demande de la famille : tous les états lui ont été communiqués");
        let vide = t("eva_d", "evaluations_pedagogie", Portee::Etablissement).perso().export().tout_exportable("  ");
        let sans_etat = t("eva_e", "evaluations_pedagogie", Portee::Etablissement).perso().export().hors_export(&["par"]);
        let longue_creuse = t("eva_f", "evaluations_pedagogie", Portee::Etablissement)
            .perso()
            .export()
            .tout_exportable("rien à signaler dans cette table, tout va bien");
        let ancienne = t("ent_note_x", "evaluations_pedagogie", Portee::Etablissement)
            .perso()
            .export()
            .hors_export(&["par"]);
        let hors_eleve = t("ent_note_y", "evaluations_pedagogie", Portee::Etablissement)
            .perso()
            .export()
            .hors_export_par_eleve(
                "registre de l'établissement : aucun élève, jamais dans l'extrait d'un élève",
            );
        let mut cols = BTreeMap::new();
        for n in [
            "eva_a",
            "eva_b",
            "eva_c",
            "eva_d",
            "eva_f",
            "ent_note_x",
            "ent_note_y",
        ] {
            cols.insert(n.to_string(), vec!["id".to_string(), "etat".to_string()]);
        }
        cols.insert("eva_e".to_string(), vec!["id".to_string(), "par".to_string()]);
        assert_eq!(
            eva_a_etat_sans_decision(
                &[
                    seul,
                    cond,
                    raison,
                    vide,
                    sans_etat,
                    longue_creuse,
                    ancienne,
                    hors_eleve
                ],
                &cols
            ),
            vec!["eva_a", "eva_d", "eva_f", "ent_note_x"]
        );
        // Contenu de la justification : qui a reçu ou rédigé ?
        assert!(justification_valable(
            "message de la famille et réponse qui lui a été adressée"
        ));
        assert!(!justification_valable("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        assert!(!justification_valable(
            "une raison assez longue mais sans destinataire"
        ));
        assert!(!justification_valable("famille"));
        // Détection d'état par le nom : au-delà de `etat` / `statut` / `publiee_le`.
        for col in [
            "etat",
            "statut_ligne",
            "publiee_le",
            "retrait_le",
            "annule_le",
            "cloture_le",
            "archivee_le",
            "supprime_le",
        ] {
            assert!(est_colonne_d_etat(col), "{col}");
        }
        assert!(!est_colonne_d_etat("cree_le") && !est_colonne_d_etat("valeur"));
    }

    /// Faible 9 (passe 6) : la table de reprise des appréciations n'est pas exportée ; et si quelqu'un l'exporte un jour sans
    /// condition, la garde de déclaration (étendue aux `ent_note_*`) le voit — le test éprouve la garde, pas seulement le registre.
    #[test]
    fn la_table_de_reprise_des_appreciations_n_est_pas_exportee_sans_condition() {
        let c = *classer("ent_note_appreciation").expect("classée");
        assert!(
            !c.export_portabilite,
            "ent_note_appreciation : retirée de l'export jusqu'à G3 (F4)"
        );
        assert!(
            c.export_si.is_none(),
            "ent_note_appreciation : une condition d'export suppose un export décidé"
        );
        // Mutation : exportée sans rien d'autre → la garde la signale.
        let mut exportee = c;
        exportee.export_portabilite = true;
        assert_eq!(
            eva_exportees_sans_declaration(&[exportee]),
            vec!["ent_note_appreciation"]
        );
        // Exportée avec une condition → la garde ne la signale plus (la condition devient l'affaire de la revue).
        exportee.export_si = Some("x.etat = 'validee'");
        assert!(eva_exportees_sans_declaration(&[exportee]).is_empty());
    }

    /// Passe 6 (Moyen 5) : les tables `ent_note_*` du journal et des rebuts ne sont pas exportées ; l'archive des notes l'est
    /// sous condition de publication du devoir historique, sans l'auteur ; le registre des périodes et le journal d'export du
    /// personnel sont déclarés hors extrait par élève (avec une raison écrite valable).
    #[test]
    fn les_tables_ent_note_et_le_journal_du_personnel_sont_classes() {
        for nom in [
            "ent_note_correction",
            "ent_note_doublon_archive",
            "ent_note_periode_journal",
            "ent_note_appreciation",
        ] {
            assert!(
                !classer(nom).expect("classée").export_portabilite,
                "{nom} : interne, jamais exportée"
            );
        }
        let archive = classer("ent_note_archive").expect("classée");
        assert!(
            archive.export_portabilite && archive.export_si.is_some(),
            "ent_note_archive : export conditionné"
        );
        for col in ["auteur_user_id", "updated_by_user_id"] {
            assert!(
                archive.colonnes_hors_export.contains(&col),
                "ent_note_archive : {col} hors export"
            );
        }
        for nom in ["ent_note_periode", "ent_eva_export"] {
            let raison = classer(nom).expect("classée").hors_export_par_eleve;
            assert!(
                raison.is_some_and(justification_valable_hors_eleve),
                "{nom} : hors extrait par élève, raison écrite"
            );
        }
    }

    /// Colonnes qui rattachent une ligne à une personne (élève, famille, compte) : une table qui en porte une ne peut pas être
    /// déclarée « hors extrait par élève » (contre-revue du pilote, passe 6, M-A).
    const COLONNES_DE_RATTACHEMENT_A_UNE_PERSONNE: &[&str] = &[
        "resultat_id",
        "enseignement_externe_id",
        "rattrapage_id",
        "user_id",
        "personne_id",
        "beneficiaire_id",
        "enfant_id",
        "responsable_id",
    ];

    /// Raison d'une table hors extrait par élève : au moins quatre mots et elle dit pourquoi aucun élève n'y est rattaché.
    pub fn justification_valable_hors_eleve(raison: &str) -> bool {
        let r = raison.trim().to_lowercase();
        r.len() >= 20
            && r.split_whitespace().count() >= 4
            && (r.contains("élève") || r.contains("eleve"))
    }

    /// Une table « hors extrait par élève » est exportable pour la personne, sa raison est écrite et la BASE confirme qu'elle
    /// n'a aucune colonne `eleve_id` (sinon la déclaration cacherait des lignes d'élève).
    #[tokio::test]
    async fn hors_export_par_eleve_est_justifie_et_sans_eleve() {
        for c in REGISTRE
            .iter()
            .filter(|c| c.hors_export_par_eleve.is_some())
        {
            assert!(
                c.export_portabilite,
                "{} : « hors extrait par élève » suppose une table exportable",
                c.nom
            );
            assert!(
                c.hors_export_par_eleve
                    .is_some_and(justification_valable_hors_eleve),
                "{} : raison « hors extrait par élève » insuffisante",
                c.nom
            );
        }
        let Some(pool) = base().await else {
            // M-A : en CI (GitHub Actions) la base existe toujours : la vérification ne doit jamais y sauter en silence.
            assert!(
                std::env::var("GITHUB_ACTIONS").is_err(),
                "CI sans base : la vérification « sans eleve_id » n'a pas été exécutée"
            );
            return eprintln!("SAUT : ENT_DATABASE_URL absente, la vérification « sans eleve_id » n'a PAS été exécutée");
        };
        let colonnes = colonnes_des_tables(&pool).await;
        for c in REGISTRE
            .iter()
            .filter(|c| c.hors_export_par_eleve.is_some())
        {
            let cols = colonnes
                .get(c.nom)
                .unwrap_or_else(|| panic!("{} : table introuvable", c.nom));
            // Contre-revue du pilote (passe 6, M-A) : toute clé qui rattache une ligne à une personne compte, pas seulement
            // `eleve_id` (l'assembleur de l'extrait rattache aussi par résultat, enseignement externe ou rattrapage).
            assert!(
                !cols.iter().any(|x| x.starts_with("eleve")
                    || COLONNES_DE_RATTACHEMENT_A_UNE_PERSONNE.contains(&x.as_str())),
                "{} : déclarée hors extrait par élève mais porte une colonne d'élève ({cols:?})",
                c.nom
            );
        }
    }

    /// M4 / M5 / F3 : ce qui n'est pas communiqué à la famille n'est pas exporté.
    #[test]
    fn les_tables_internes_de_rattrapage_et_de_declaration_ne_sont_pas_exportees() {
        for nom in ["eva_rattrapage_historique", "eva_rattrapage_autorise", "eva_dispense_port"] {
            let c = classer(nom).expect("classée");
            assert!(!c.export_portabilite, "{nom} ne doit pas être exportée (D-069)");
        }
        // Contre-revue du pilote (Moyen 1) : l'enseignement externe sort avec une moyenne publiée (sa matière et son
        // organisme donnent son sens à la moyenne), jamais sans condition ni avec le référent, l'auteur ou la décision interne.
        let ens = classer("eva_enseignement_externe").expect("classée");
        assert!(ens.export_portabilite && ens.export_si.is_some(), "eva_enseignement_externe : export conditionné");
        for col in ["referent", "declare_par", "compte_moyenne_generale"] {
            assert!(ens.colonnes_hors_export.contains(&col), "eva_enseignement_externe : {col} hors export");
        }
        for nom in ["eva_rattrapage", "eva_moyenne_statut"] {
            assert!(classer(nom).expect("classée").export_si.is_some(), "{nom} : condition d'état attendue");
        }
    }

    #[test]
    fn regles_de_coherence_internes() {
        for c in REGISTRE {
            if c.portee == Portee::Etablissement {
                assert!(c.colonne_etablissement, "{} : portée établissement => colonne", c.nom);
            }
            if c.sante {
                assert!(c.donnees_personnelles, "{} : santé => données personnelles", c.nom);
            }
            if matches!(c.fichiers, Fichiers::Bytea | Fichiers::ObjetAvecResidu) {
                assert!(c.donnees_personnelles || c.nom.ends_with("_piece"), "{}", c.nom);
            }
            // E9 : tout ce qui ressemble à une file d'envoi / jeton doit être déclaré.
            let suspect = ["outbox", "envoi", "invitation", "verification"]
                .iter()
                .any(|m| c.nom.contains(m));
            if suspect {
                assert!(
                    c.est_file_envoi(),
                    "{} ressemble à une file d'envoi : la déclarer « à neutraliser » (E9)",
                    c.nom
                );
            }
            // Un état éphémère n'est pas exportable.
            if c.retention == Retention::Ephemere {
                assert!(!c.export_portabilite, "{} : éphémère => pas d'export", c.nom);
            }
        }
    }

    struct Colonnes {
        etab_present: bool,
        etab_not_null: bool,
        rls: bool,
        horodatage: bool,
        bytea: bool,
        storage_key: bool,
    }

    async fn catalogue(conn: &mut PgConnection) -> Vec<(String, Colonnes)> {
        let lignes = sqlx::query(
            r#"
            SELECT c.relname AS nom,
                   EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0
                           AND NOT a.attisdropped AND a.attname = 'etablissement_id') AS etab,
                   EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0
                           AND NOT a.attisdropped AND a.attname = 'etablissement_id'
                           AND a.attnotnull) AS etab_nn,
                   c.relrowsecurity AS rls,
                   EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0
                           AND NOT a.attisdropped
                           AND format_type(a.atttypid, a.atttypmod) LIKE 'timestamp%') AS horo,
                   EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0
                           AND NOT a.attisdropped AND a.atttypid = 'bytea'::regtype) AS bytea,
                   EXISTS (SELECT 1 FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attnum > 0
                           AND NOT a.attisdropped AND a.attname = 'storage_key') AS skey
            FROM pg_class c
            WHERE c.relnamespace = 'public'::regnamespace AND c.relkind IN ('r', 'p') AND NOT c.relispartition
            ORDER BY c.relname
            "#,
        )
        .fetch_all(&mut *conn)
        .await
        .expect("catalogue");
        lignes
            .iter()
            .map(|r| {
                (
                    r.get::<String, _>("nom"),
                    Colonnes {
                        etab_present: r.get("etab"),
                        etab_not_null: r.get("etab_nn"),
                        rls: r.get("rls"),
                        horodatage: r.get("horo"),
                        bytea: r.get("bytea"),
                        storage_key: r.get("skey"),
                    },
                )
            })
            .collect()
    }

    /// Base locale de test migrée (sans `PgEnt` : pas de configuration passkey requise).
    async fn base() -> Option<sqlx::PgPool> {
        let url = crate::url_guard::url_labo_ou_echec()?;
        crate::url_guard::assert_local_postgres_url(&url).expect("base locale");
        let pool = sqlx::PgPool::connect(&url).await.expect("connect");
        crate::migrate::apply_socle_migrations(&pool).await.expect("migrate");
        Some(pool)
    }

    #[tokio::test]
    async fn chaque_table_de_la_base_est_classee_et_conforme() {
        let Some(pool) = base().await else { return };
        let mut conn = pool.acquire().await.expect("conn");
        let cat = catalogue(&mut conn).await;

        let en_base: BTreeSet<&str> = cat.iter().map(|(n, _)| n.as_str()).collect();
        let classees: BTreeSet<&str> = REGISTRE.iter().map(|c| c.nom).collect();
        let non_classees: Vec<_> = en_base.difference(&classees).collect();
        let obsoletes: Vec<_> = classees.difference(&en_base).collect();
        assert!(
            non_classees.is_empty(),
            "tables NON classées dans registre_donnees.rs (D-037, E12) : {non_classees:?}"
        );
        assert!(obsoletes.is_empty(), "entrées du registre sans table : {obsoletes:?}");

        let mut erreurs: Vec<String> = Vec::new();
        for (nom, col) in &cat {
            let c = classer(nom).expect("classée");
            if c.colonne_etablissement != col.etab_present {
                erreurs.push(format!(
                    "{nom} : colonne etablissement_id {} en base, {} au registre",
                    col.etab_present, c.colonne_etablissement
                ));
            }
            let nullable = col.etab_present && !col.etab_not_null;
            let etab_ok = col.etab_present && !nullable;
            let sans_etab_declare = c.exception(Exception::EtabNullable);
            if c.portee == Portee::Etablissement {
                if !etab_ok && sans_etab_declare.is_none() {
                    erreurs.push(format!("{nom} : « par établissement » sans etablissement_id NOT NULL"));
                }
                if etab_ok && sans_etab_declare.is_some() {
                    erreurs.push(format!("{nom} : exception EtabNullable inutile (retirer)"));
                }
                if !col.rls && c.exception(Exception::SansRls).is_none() {
                    erreurs.push(format!("{nom} : « par établissement » sans RLS"));
                }
                if col.rls && c.exception(Exception::SansRls).is_some() {
                    erreurs.push(format!("{nom} : exception SansRls inutile (RLS posée, retirer)"));
                }
            } else {
                if sans_etab_declare.is_some() || c.exception(Exception::SansRls).is_some() {
                    erreurs.push(format!("{nom} : exceptions établissement sans objet hors portée établissement"));
                }
            }
            if !col.horodatage && c.exception(Exception::SansHorodatage).is_none() {
                erreurs.push(format!("{nom} : aucun horodatage et pas d'exception déclarée (E6)"));
            }
            if col.horodatage && c.exception(Exception::SansHorodatage).is_some() {
                erreurs.push(format!("{nom} : exception SansHorodatage inutile (retirer)"));
            }
            if col.bytea && !matches!(c.fichiers, Fichiers::Bytea | Fichiers::ObjetAvecResidu) {
                erreurs.push(format!("{nom} : colonne BYTEA non déclarée (Fichiers::Bytea, E5)"));
            }
            if !col.bytea && c.fichiers == Fichiers::Bytea {
                erreurs.push(format!("{nom} : déclarée BYTEA mais plus de colonne BYTEA (mettre à jour)"));
            }
            if c.fichiers == Fichiers::ObjetAvecResidu && !(col.bytea && col.storage_key) {
                erreurs.push(format!("{nom} : « objet avec résidu » sans colonne BYTEA ou sans storage_key (passer en Objet)"));
            }
            if col.storage_key
                && !matches!(c.fichiers, Fichiers::Objet | Fichiers::Bytea | Fichiers::ObjetAvecResidu)
            {
                erreurs.push(format!("{nom} : colonne storage_key non déclarée (Fichiers::Objet)"));
            }
        }
        assert!(erreurs.is_empty(), "registre non conforme :\n{}", erreurs.join("\n"));
    }

    /// **Partitions** (premier usage dans ScolIA, migration 2546) : une partition est couverte par son parent. Le
    /// catalogue ne classe que le parent ; ici chaque partition doit en plus porter, **elle-même**, la RLS stricte
    /// (une requête qui la vise directement ne passe pas par la politique du parent), FORCE, la politique
    /// d'établissement et le déclencheur TRUNCATE (ajout seul). Aucune garde n'est affaiblie pour les autres tables.
    #[tokio::test]
    async fn chaque_partition_est_couverte_par_son_parent() {
        let Some(pool) = base().await else { return };
        let lignes: Vec<(String, String, bool, bool, bool, bool)> = sqlx::query_as(
            "SELECT c.relname::text, p.relname::text, c.relrowsecurity, c.relforcerowsecurity,
                    EXISTS (SELECT 1 FROM pg_policies o WHERE o.schemaname = 'public' AND o.tablename = c.relname
                             AND o.policyname = 'ent_rls_etablissement'
                             AND o.qual LIKE '%ent_rls_strict()%' AND o.with_check LIKE '%ent_rls_strict()%'),
                    EXISTS (SELECT 1 FROM pg_trigger t WHERE t.tgrelid = c.oid AND NOT t.tgisinternal
                             AND (t.tgtype & 32) <> 0)
               FROM pg_class c
               JOIN pg_inherits i ON i.inhrelid = c.oid
               JOIN pg_class p ON p.oid = i.inhparent
              WHERE c.relnamespace = 'public'::regnamespace AND c.relispartition AND c.relkind = 'r'
              ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .expect("partitions");
        assert!(!lignes.is_empty(), "au moins une partition de traces (migration 2546)");
        let mut erreurs: Vec<String> = Vec::new();
        for (nom, parent, rls, force, politique, truncate) in &lignes {
            match classer(parent) {
                None => erreurs.push(format!("{nom} : parent {parent} non classé")),
                Some(c) if c.portee != Portee::Etablissement => {
                    erreurs.push(format!("{nom} : parent {parent} hors portée établissement"))
                }
                Some(_) => {}
            }
            if classer(nom).is_some() {
                erreurs.push(format!("{nom} : une partition ne se classe pas, c'est son parent qui l'est"));
            }
            if !rls || !force {
                erreurs.push(format!("{nom} : RLS ou FORCE absente sur la partition elle-même"));
            }
            if !politique {
                erreurs.push(format!("{nom} : politique d'établissement stricte absente sur la partition"));
            }
            if !truncate {
                erreurs.push(format!("{nom} : déclencheur TRUNCATE (ajout seul) absent sur la partition"));
            }
        }
        assert!(erreurs.is_empty(), "partitions non conformes :\n{}", erreurs.join("\n"));
    }

    /// Liste lisible des tables non conformes (dette déclarée) : exécutée pour
    /// que le décompte reste vérifié par la CI et visible avec `--nocapture`.
    #[test]
    fn dette_declaree_comptee() {
        let sans_rls = REGISTRE.iter().filter(|c| c.exception(Exception::SansRls).is_some()).count();
        let sans_horo = REGISTRE.iter().filter(|c| c.exception(Exception::SansHorodatage).is_some()).count();
        let etab_nullable = REGISTRE.iter().filter(|c| c.exception(Exception::EtabNullable).is_some()).count();
        let hors_etab = REGISTRE
            .iter()
            .filter(|c| !c.colonne_etablissement)
            .count();
        println!(
            "dette déclarée : {sans_rls} sans RLS, {sans_horo} sans horodatage, {etab_nullable} établissement nullable, {hors_etab} sans etablissement_id sur {} tables",
            REGISTRE.len()
        );
        assert!(REGISTRE.len() > 300);
    }

    /// Toutes les actions de neutralisation s'exécutent sur le schéma réel
    /// (colonnes et statuts valides), dans une transaction annulée.
    #[tokio::test]
    async fn neutralisation_s_execute_sur_toute_la_base_sans_effet_persistant() {
        let Some(pool) = base().await else { return };
        let mut tx = pool.begin().await.expect("tx");
        let r = neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Tout)
            .await
            .expect("neutralisation globale");
        let attendues = REGISTRE.iter().filter(|c| c.est_file_envoi()).count();
        assert_eq!(r.tables.len(), attendues, "une ligne de rapport par table classée");
        tx.rollback().await.expect("rollback");

        let mut tx = pool.begin().await.expect("tx");
        let id = Uuid::new_v4();
        let r = neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Etablissement(id))
            .await
            .expect("neutralisation d'un établissement");
        assert_eq!(r.total_neutralise(), 0);
        tx.rollback().await.expect("rollback");
    }

    /// Cas réel : files remplies sur un établissement ; après neutralisation, plus
    /// rien d'envoyable, les autres établissements sont intacts, et une seconde
    /// exécution ne trouve plus rien (idempotence).
    #[tokio::test]
    async fn neutralisation_suspend_les_files_d_un_etablissement() {
        let Some(pool) = base().await else { return };
        let mut tx = pool.begin().await.expect("tx");
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let user = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_user (id, email, password_hash) VALUES ($1, $2, 'x')")
            .bind(user)
            .bind(format!("{user}@exemple.test"))
            .execute(&mut *tx)
            .await
            .expect("user");

        for etab in [a, b] {
            // courriel / notification en attente
            sqlx::query(
                "INSERT INTO ent_notification_envoi
                   (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps,
                    source_type, source_id, cle_dedup, statut)
                 VALUES ($1, $2, $3, 'email', 'test', 't', 'c', 'systeme', $2, $4, 'en_attente'),
                        ($5, $2, $3, 'sms', 'test', 't', 'c', 'systeme', $2, $6, 'envoi')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(user)
            .bind(format!("k1-{}", Uuid::new_v4()))
            .bind(Uuid::new_v4())
            .bind(format!("k2-{}", Uuid::new_v4()))
            .execute(&mut *tx)
            .await
            .expect("notification_envoi");
            // courriel d'inscription à envoyer
            sqlx::query(
                "INSERT INTO ent_inscription_envoi
                   (id, etablissement_id, cle, kind, destinataire, sujet, corps, statut)
                 VALUES ($1, $2, $3, 'information', 'a@exemple.test', 's', 'c', 'a_envoyer')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(format!("cle-{}", Uuid::new_v4()))
            .execute(&mut *tx)
            .await
            .expect("inscription_envoi");
            // session : état éphémère
            let _ = etab;
        }

        let r = neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Etablissement(a))
            .await
            .expect("neutralisation");
        let ligne = |t: &str| r.tables.iter().find(|l| l.table == t).expect("ligne").clone();
        assert_eq!(ligne("ent_notification_envoi").lignes, 2);
        assert_eq!(ligne("ent_notification_envoi").action, "suspendu");
        assert_eq!(ligne("ent_inscription_envoi").lignes, 1);
        assert_eq!(ligne("ent_mail_outbox").action, "journal_seul");

        let restant = |etab: Uuid| {
            let q = sqlx::query_scalar::<_, i64>(
                "SELECT (SELECT count(*) FROM ent_notification_envoi
                          WHERE etablissement_id = $1 AND statut IN ('en_attente', 'envoi'))
                      + (SELECT count(*) FROM ent_inscription_envoi
                          WHERE etablissement_id = $1 AND statut = 'a_envoyer')",
            )
            .bind(etab);
            q
        };
        assert_eq!(restant(a).fetch_one(&mut *tx).await.unwrap(), 0, "A neutralisé");
        assert_eq!(restant(b).fetch_one(&mut *tx).await.unwrap(), 3, "B intact");

        // Idempotence.
        let r2 = neutraliser_files_restauration(&mut tx, PerimetreNeutralisation::Etablissement(a))
            .await
            .expect("2e passage");
        assert_eq!(r2.total_neutralise(), 0);

        // Les éléments suspendus sont conservés avec un statut explicite.
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_notification_envoi
              WHERE etablissement_id = $1 AND statut = 'ignore'
                AND motif = 'neutralise_restauration'",
        )
        .bind(a)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        assert_eq!(n, 2);
        tx.rollback().await.expect("rollback");
    }
}
