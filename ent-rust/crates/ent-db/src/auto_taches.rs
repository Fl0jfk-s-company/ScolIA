//! Socle 31, lot AU1 : **registre des tâches de fond**. Chaque tâche que le serveur lance seul est **déclarée** ici (code
//! stable, socle propriétaire, libellé, période, effet vers l'extérieur ou non) ; le passage d'une tâche déclarée
//! (`PgEnt::tache_de_fond`) prend un **verrou consultatif** (deux instances ne font jamais la même tâche en même temps,
//! DR-04) et écrit un **passage** dans `ent_plateforme_tache_passage` (début, fin, résultat, nombre d'objets, erreur
//! codée). Une tâche non déclarée est refusée (test CI : `tache_de_fond("…")` dans le code ⇒ déclarée ici).
//!
//! Les boucles de `ent-api/src/taches.rs` passent par ce registre au fil des lots (AU1 : les trois premières ; les autres
//! suivent sans changement de comportement). Ici, aucun accès aux données d'un établissement.

use crate::personnels::db;
use crate::service::{EntDbError, PgEnt};
use chrono::Utc;
use std::future::Future;
use uuid::Uuid;

/// Une tâche de fond déclarée par son socle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TacheDeclaree {
    pub code: &'static str,
    /// Numéro du socle propriétaire.
    pub socle: u8,
    pub libelle: &'static str,
    /// Période nominale entre deux passages, en secondes.
    pub periode_secondes: u32,
    /// Touche l'extérieur (familles, élèves, tiers) : neutralisée après une restauration (E9).
    pub externe: bool,
}

const fn t(
    code: &'static str,
    socle: u8,
    libelle: &'static str,
    periode_secondes: u32,
    externe: bool,
) -> TacheDeclaree {
    TacheDeclaree {
        code,
        socle,
        libelle,
        periode_secondes,
        externe,
    }
}

/// Catalogue (compilé, revu). Trié par code ; un code est stable.
pub const TACHES: &[TacheDeclaree] = &[
    t(
        "absences.impacts",
        15,
        "Impact des absences à venir sur l'emploi du temps",
        3600,
        false,
    ),
    t(
        "absences.purge_pieces",
        15,
        "Purge des pièces d'absences de personnel",
        3600,
        false,
    ),
    t(
        "absences.sollicitations",
        15,
        "Sollicitations de remplacement",
        60,
        true,
    ),
    t(
        "accueil.registre",
        14,
        "Anonymisation du registre des visiteurs",
        3600,
        false,
    ),
    t(
        "achats.passage",
        44,
        "Achats récurrents et relances des demandes",
        3600,
        true,
    ),
    t(
        "afaire.rapprochement",
        29,
        "Rapprochement des à-faire",
        300,
        false,
    ),
    t(
        "agenda.reservations_edt",
        19,
        "Réservations de lieux et emploi du temps",
        300,
        false,
    ),
    t(
        "annee.jalons",
        29,
        "Recalcul des dates du calendrier de l'année",
        86400,
        false,
    ),
    t(
        "appel.operations.purge",
        12,
        "Effacement des gestes d'appel faits sans réseau",
        600,
        false,
    ),
    t(
        "assiduite.arret_mois",
        12,
        "Arrêt du décompte d'assiduité du mois terminé",
        60,
        false,
    ),
    t(
        "assiduite.relance_justificatif",
        12,
        "Relance graduée des absences sans motif",
        3600,
        true,
    ),
    t(
        "assiduite.signalements",
        12,
        "Propositions de signalement d'absentéisme",
        21600,
        false,
    ),
    t(
        "assiduite.verification",
        12,
        "Vérification de l'assiduité",
        60,
        false,
    ),
    t(
        "automatismes.quotidien",
        9,
        "Rappels et préparations automatiques",
        3600,
        true,
    ),
    t(
        "cahier.resume_hebdomadaire",
        24,
        "Résumé du travail de la semaine envoyé aux familles le dimanche soir",
        900,
        true,
    ),
    t("cdi.non_arrives", 45, "Alerte à la vie scolaire des élèves attendus au CDI et non arrivés", 300, false),
    t(
        "comptabilite.faits",
        48,
        "Comptabilisation des factures et règlements, contrôle des pièces sans écriture",
        3600,
        false,
    ),
    t(
        "comptes.relances_activation",
        28,
        "Rappel des comptes invités jamais activés (trois puis dix jours après), fermeture des invitations sans suite",
        3600,
        false,
    ),
    t(
        "conservation.purges",
        27,
        "Purges de conservation et alertes d'accès",
        3600,
        false,
    ),
    t(
        "controles.passage",
        31,
        "Passage des contrôles de cohérence",
        3600,
        false,
    ),
    t(
        "copies.repro",
        44,
        "Rappel des copies à retirer et effacement des fichiers à imprimer",
        3600,
        true,
    ),
    t(
        "delegation.balayage",
        1,
        "Expiration des délégations échues",
        600,
        false,
    ),
    // Le socle N1 (demandes) n'a pas de numéro : rattaché au 29 (à-faire), comme dans SOCLES.md.
    t(
        "demandes.hse_non_declarees",
        29,
        "Heures accordées sans aucune séance déclarée à la fin de la période",
        3600,
        true,
    ),
    t(
        "demandes.ouverture",
        29,
        "Ouverture des démarches par défaut",
        600,
        false,
    ),
    t(
        "demandes.purge",
        29,
        "Effacement des demandes en fin de conservation",
        600,
        false,
    ),
    t(
        "demandes.retards",
        29,
        "Avis au service quand une demande dépasse son délai",
        3600,
        true,
    ),
    t(
        "discipline.effacement_sanctions",
        13,
        "Effacement des sanctions échues",
        3600,
        false,
    ),
    t(
        "discipline.rappels_retenue",
        13,
        "Rappels de retenue",
        3600,
        true,
    ),
    t(
        "discipline.seances_retenue",
        13,
        "Création des séances de retenue à venir",
        86400,
        false,
    ),
    t(
        "discipline.vigilance",
        13,
        "Vigilance disciplinaire",
        3600,
        false,
    ),
    t(
        "documents.analyse",
        7,
        "Analyse antivirus des pièces déposées",
        60,
        false,
    ),
    t(
        "documents.envois_lots",
        7,
        "Envois de documents par lot",
        30,
        true,
    ),
    t(
        "droits.echeances",
        27,
        "Alertes avant l'échéance des demandes de droits",
        3600,
        false,
    ),
    t(
        "ecole.appels_retard",
        50,
        "Alerte des appels en retard au premier degré",
        600,
        false,
    ),
    t(
        "edt.accuses",
        10,
        "Alerte des changements d'emploi du temps non vus",
        300,
        true,
    ),
    t(
        "edt.regeneration",
        10,
        "Séances recalculées après un changement de calendrier, de grille ou de service",
        60,
        false,
    ),
    t(
        "eleve.doublons",
        2,
        "Détection des doublons d'élèves",
        3600,
        false,
    ),
    t(
        "eleve.tache_quotidienne",
        2,
        "Statuts, majorité et identités effectives",
        3600,
        false,
    ),
    t(
        "espaces.passage",
        17,
        "Espaces de travail : propositions, purge et analyse des fichiers",
        60,
        false,
    ),
    t(
        "evaluations.mises_en_ligne",
        21,
        "Mises en ligne programmées des bulletins",
        300,
        true,
    ),
    t(
        "evaluations.publications_auto",
        21,
        "Publications automatiques des évaluations",
        300,
        true,
    ),
    t(
        "examens.campagnes_relances",
        38,
        "Relances avant la date limite des demandes d'aménagement",
        3600,
        false,
    ),
    t(
        "examens.rappel_veille",
        38,
        "Rappel la veille d'une épreuve aux candidats et aux surveillants",
        3600,
        false,
    ),
    t(
        "finances.facturation",
        43,
        "Passe de facturation (brouillons et relances proposées)",
        3600,
        false,
    ),
    t("formulaires.avis", 18, "Avis de publication et relances des formulaires", 3600, true),
    t(
        "inclusion.delegations",
        35,
        "Rappel aux responsables avant la fin d'un accès de personne de confiance",
        21600,
        false,
    ),
    t(
        "inscriptions.accueil_envois",
        3,
        "Expédition des messages de rendez-vous et de portes ouvertes",
        5,
        true,
    ),
    t(
        "inscriptions.accueil_purge",
        3,
        "Purge des rendez-vous et visiteurs au terme de leur conservation",
        3600,
        false,
    ),
    t(
        "inscriptions.campagnes_programmees",
        3,
        "Ouverture et fermeture programmées des campagnes",
        3600,
        true,
    ),
    t(
        "inscriptions.decisions_echues",
        3,
        "Publication des décisions d'inscription programmées",
        5,
        true,
    ),
    t(
        "inscriptions.envois",
        3,
        "Expédition des envois d'inscription",
        5,
        true,
    ),
    t(
        "inscriptions.rdv_reconfirmations",
        3,
        "Reconfirmation et purge des rendez-vous d'inscription",
        3600,
        true,
    ),
    t(
        "inscriptions.sans_reponse",
        3,
        "Réinscriptions sans réponse à l'échéance",
        3600,
        false,
    ),
    t(
        "internat.rappels",
        41,
        "Rappels d'appel de l'internat",
        60,
        true,
    ),
    t(
        "internat.sorties",
        41,
        "Suivi des sorties de l'internat",
        60,
        true,
    ),
    t("materiel.preventif", 44, "Entretien préventif et fin des conventions de locaux", 3600, true),
    t("materiel.rentree", 44, "Rappel des tâches de rentrée", 3600, true),
    t("materiel.veille", 44, "Alertes d'astreinte et relais", 60, true),
    t(
        "messagerie.courriels_secours",
        16,
        "E-mail de secours des messages restés non lus",
        60,
        true,
    ),
    t(
        "notifications.expedition",
        8,
        "Expédition des notifications",
        300,
        true,
    ),
    t(
        "orientation.rappels",
        37,
        "Rappels d'activités, de rencontres, d'échéances Affelnet et Parcoursup, et des suivis sans solution",
        3600,
        true,
    ),
    t(
        "paie.heures_dsn",
        15,
        "Heures constatées, file DSN et rattrapages",
        300,
        false,
    ),
    t(
        "paiements.mandats_caducs",
        25,
        "Mandats de prélèvement sans collecte depuis 36 mois : avis puis caducité",
        3600,
        true,
    ),
    t(
        "periscolaire.non_recuperes",
        43,
        "Départs des activités clos et élèves non récupérés signalés au personnel",
        60,
        false,
    ),
    t(
        "periscolaire.propositions",
        43,
        "Places périscolaires proposées et restées sans réponse : passage à la famille suivante",
        21600,
        false,
    ),
    t(
        "personnel.echeances",
        14,
        "Échéances du personnel et avenants échus",
        21600,
        false,
    ),
    t(
        "pilotage.resume_hebdo",
        47,
        "Résumé hebdomadaire de pilotage aux personnes abonnées",
        3600,
        true,
    ),
    t(
        "planning.remplacements",
        15,
        "Avancement des remplacements",
        60,
        false,
    ),
    t(
        "portail.nettoyage",
        29,
        "Effacement des rappels personnels de l'année passée et des nombres d'audience anciens",
        3600,
        false,
    ),
    t(
        "publications.echeances",
        17,
        "Envoi des publications programmées et fin d'affichage",
        60,
        true,
    ),
    t(
        "publications.resume",
        17,
        "Résumé hebdomadaire des publications non lues",
        900,
        true,
    ),
    t(
        "rcd.remontees",
        15,
        "Remontées hebdomadaires du remplacement de courte durée",
        3600,
        false,
    ),
    t(
        "rdv.liens_rompus",
        19,
        "Rendez-vous dont le lien avec l'enfant est rompu",
        300,
        false,
    ),
    t("rdv.rappels", 19, "Rappels de rendez-vous", 300, true),
    t(
        "regles.balayage",
        31,
        "Passage des règles de l'établissement",
        3600,
        false,
    ),
    t(
        "remplacements.purge",
        15,
        "Effacement des demandes de remplacement échues",
        3600,
        false,
    ),
    t(
        "repas.inscriptions",
        40,
        "Inscription à la restauration des élèves dont l'inscription vient d'être validée",
        900,
        false,
    ),
    t(
        "repas.previsions",
        40,
        "Prévisions de repas figées à J-7, J-1 et le jour même",
        900,
        false,
    ),
    t(
        "repas.rappels",
        40,
        "Rappel hebdomadaire aux familles qui n'ont rien réservé pour la semaine suivante",
        3600,
        true,
    ),
    t(
        "repas.signal_cpe",
        40,
        "Information au CPE quand un demi-pensionnaire présent ne passe plus au self (désactivée par défaut)",
        21600,
        false,
    ),
    t(
        "rgpd.conformite",
        27,
        "Gels, sorties d'élèves et effacements validés",
        3600,
        true,
    ),
    t(
        "rh.compteurs",
        49,
        "Compteurs de congés : acquisition mensuelle, décompte et recrédit",
        900,
        false,
    ),
    t("securite_locaux.echeances", 44, "Rappel des échéances de sécurité des locaux", 3600, true),
    t(
        "stages.avancement",
        39,
        "Stages : en cours, terminés, évalués selon le calendrier",
        3600,
        false,
    ),
    t(
        "stages.conventions_incompletes",
        39,
        "Avis à J-7, J-3 et J-1 des conventions de stage non signées",
        3600,
        false,
    ),
    t(
        "stages.purge",
        39,
        "Stages : purge des liens, contacts et offres qui n'ont plus d'utilité",
        86400,
        false,
    ),
    t(
        "stages.relances",
        39,
        "Stages : relances des familles (ouverture d'une période, élève sans lieu)",
        3600,
        true,
    ),
    t(
        "structure.annees_scolaires",
        5,
        "Ouvertures d'année programmées et réouvertures",
        60,
        false,
    ),
    t(
        "structure.fermetures_levees",
        5,
        "Levée des fermetures programmées",
        60,
        false,
    ),
    t(
        "suivi.alertes_dossier",
        36,
        "Avis à la cellule après un déménagement ou un nouveau responsable",
        3600,
        false,
    ),
    t(
        "suivi.demandes_sans_lecteur",
        36,
        "Avis à la direction quand une demande d'élève à un adulte de confiance n'a pas de lecteur",
        3600,
        false,
    ),
    t(
        "suivi.escalade_preoccupations",
        36,
        "Escalade des préoccupations non prises en charge",
        600,
        false,
    ),
    t(
        "suivi.lecture_massive",
        36,
        "Alerte à la cellule quand un compte ouvre beaucoup de dossiers en une heure",
        3600,
        false,
    ),
    t(
        "support.nettoyage",
        28,
        "Effacement des demandes de support closes depuis trois ans et des comparaisons de plus de deux ans",
        86400,
        false,
    ),
    t(
        "violations.echeances",
        27,
        "Échéances du registre des violations",
        3600,
        false,
    ),
    t("visio.passage", 33, "Rappels des rendez-vous en visio et fermeture des salles dépassées", 60, true),
    t(
        "visio.purge",
        33,
        "Purge des données de visio",
        86400,
        false,
    ),
    t(
        "voyages.passages_quotidiens",
        42,
        "Passages quotidiens des voyages",
        3600,
        true,
    ),
];

pub fn tache_declaree(code: &str) -> Option<&'static TacheDeclaree> {
    TACHES.iter().find(|t| t.code == code)
}

/// Résultat d'un passage, tel qu'enregistré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    Execute,
    /// Une autre instance tient déjà le verrou de la tâche.
    SauteVerrou,
}

/// Identifiant de verrou consultatif stable d'une tâche (hachage FNV-1a 64 bits du code).
fn cle_verrou(code: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in b"ent_auto:".iter().chain(code.as_bytes()) {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h as i64
}

impl PgEnt {
    /// Exécute **un passage** de la tâche déclarée `code` : verrou consultatif (une seule instance à la fois), puis `f`
    /// (qui renvoie le nombre d'objets traités), puis écriture du passage. Une tâche inconnue est refusée.
    pub async fn tache_de_fond<F, Fut>(
        &self,
        code: &str,
        instance: &str,
        f: F,
    ) -> Result<Passage, EntDbError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<i64, EntDbError>>,
    {
        if tache_declaree(code).is_none() {
            return Err(crate::personnels::invalide("Tâche de fond non déclarée."));
        }
        let cle = cle_verrou(code);
        let _place = self.places_taches.acquire().await.expect("sémaphore jamais fermé");
        // Le verrou est lié à la connexion : on la garde jusqu'à la fin du passage.
        let mut conn = self.pool().acquire().await.map_err(db)?;
        let pris: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(cle)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let debut = Utc::now();
        if !pris {
            Self::ecrire_passage(&mut conn, code, debut, "saute_verrou", 0, None, instance).await?;
            return Ok(Passage::SauteVerrou);
        }
        let r = f().await;
        let (resultat, objets, erreur) = match &r {
            Ok(n) => ("succes", (*n).clamp(0, i64::from(i32::MAX)) as i32, None),
            Err(_) => ("echec", 0, Some("erreur")),
        };
        let ecrit =
            Self::ecrire_passage(&mut conn, code, debut, resultat, objets, erreur, instance).await;
        let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(cle)
            .execute(&mut *conn)
            .await;
        ecrit?;
        r.map(|_| Passage::Execute)
    }

    /// Comme [`tache_de_fond`](Self::tache_de_fond), mais rend la valeur de la tâche : `Ok(None)` si une autre instance
    /// tient le verrou. Sert aux boucles dont l'appelant journalise le détail du résultat.
    pub async fn tache_de_fond_valeur<T, F, Fut>(
        &self,
        code: &str,
        instance: &str,
        f: F,
    ) -> Result<Option<T>, EntDbError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, EntDbError>>,
    {
        if tache_declaree(code).is_none() {
            return Err(crate::personnels::invalide("Tâche de fond non déclarée."));
        }
        let cle = cle_verrou(code);
        let _place = self.places_taches.acquire().await.expect("sémaphore jamais fermé");
        let mut conn = self.pool().acquire().await.map_err(db)?;
        let pris: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(cle)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let debut = Utc::now();
        if !pris {
            Self::ecrire_passage(&mut conn, code, debut, "saute_verrou", 0, None, instance).await?;
            return Ok(None);
        }
        let r = f().await;
        let (resultat, erreur) = if r.is_ok() {
            ("succes", None)
        } else {
            ("echec", Some("erreur"))
        };
        let ecrit =
            Self::ecrire_passage(&mut conn, code, debut, resultat, 0, erreur, instance).await;
        let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(cle)
            .execute(&mut *conn)
            .await;
        ecrit?;
        r.map(Some)
    }

    /// Purge du journal des passages : sans elle il grossit sans fin (les tâches à la seconde près écrivent des
    /// dizaines de milliers de lignes par jour). Les échecs sont gardés 90 jours, le reste 7 jours.
    pub async fn purger_passages_taches(&self) -> Result<u64, EntDbError> {
        let r = sqlx::query(
            "DELETE FROM ent_plateforme_tache_passage
              WHERE debut < now() - interval '90 days' OR (resultat <> 'echec' AND debut < now() - interval '7 days')",
        )
        .execute(self.pool())
        .await
        .map_err(db)?;
        Ok(r.rows_affected())
    }

    async fn ecrire_passage(
        conn: &mut sqlx::PgConnection,
        code: &str,
        debut: chrono::DateTime<Utc>,
        resultat: &str,
        objets: i32,
        erreur: Option<&str>,
        instance: &str,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_plateforme_tache_passage (id, tache_code, debut, fin, resultat, objets_traites, erreur_code, instance)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4()).bind(code).bind(debut).bind(Utc::now()).bind(resultat).bind(objets).bind(erreur).bind(instance)
        .execute(conn).await.map_err(db)?;
        Ok(())
    }

    /// Les derniers passages d'une tâche (plus récent d'abord) : « résultat, objets, instance ».
    pub async fn passages_tache(
        &self,
        code: &str,
        limite: i64,
    ) -> Result<Vec<(String, i32, String)>, EntDbError> {
        sqlx::query_as("SELECT resultat, objets_traites, instance FROM ent_plateforme_tache_passage WHERE tache_code = $1 ORDER BY debut DESC, fin DESC LIMIT $2")
            .bind(code).bind(limite.clamp(1, 200)).fetch_all(self.pool()).await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_trie_sans_doublon_et_codes_valides() {
        let codes: Vec<&str> = TACHES.iter().map(|t| t.code).collect();
        let mut tries = codes.clone();
        tries.sort_unstable();
        tries.dedup();
        assert_eq!(codes, tries, "catalogue trié, sans doublon");
        for t in TACHES {
            assert!(
                t.code.len() >= 3
                    && t.code.len() <= 64
                    && t.code.chars().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || c == '_'
                        || c == '.'),
                "{}",
                t.code
            );
            assert!(t.periode_secondes >= 1 && !t.libelle.is_empty());
        }
    }

    #[test]
    fn verrous_distincts_et_stables() {
        assert_eq!(
            cle_verrou("delegation.balayage"),
            cle_verrou("delegation.balayage")
        );
        assert_ne!(
            cle_verrou("delegation.balayage"),
            cle_verrou("structure.fermetures_levees")
        );
    }

    /// CI : tout `tache_de_fond("code"` et `tache_de_fond_valeur("code"` du serveur est déclaré au catalogue.
    #[test]
    fn toute_tache_utilisee_est_declaree() {
        let taches = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ent-api/src/taches.rs"
        ))
        .expect("taches.rs");
        let mut n = 0;
        for appel in ["tache_de_fond(", "tache_de_fond_valeur("] {
            for morceau in taches.split(appel).skip(1) {
                let code = morceau
                    .trim_start()
                    .strip_prefix('"')
                    .and_then(|m| m.split('"').next())
                    .expect("code de tâche écrit en toutes lettres");
                assert!(
                    tache_declaree(code).is_some(),
                    "tâche non déclarée : {code}"
                );
                n += 1;
            }
        }
        assert!(
            n >= 3,
            "au moins trois tâches passent par le registre (trouvé : {n})"
        );
    }
}
