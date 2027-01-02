//! **Nettoyages automatiques déjà en place** (socle 27), confrontés au catalogue des durées de conservation.
//!
//! Des tâches de fond effacent certaines données selon leurs propres réglages, sans attendre la validation d'une règle. Une page qui
//! n'afficherait que le catalogue mentirait donc sur ce qui est vraiment gardé. Ce module dit, par catégorie, ce que chaque tâche
//! applique : la valeur vient du réglage ou de la constante que la tâche lit elle-même, jamais d'une copie.
//!
//! [`TACHES`] liste les tâches ; un test la confronte aux appels du planificateur (`ent-api/src/taches.rs`, `purge.rs`).

use crate::conservation::categorie_de_nom;
use crate::service::EntDbError;
use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

/// Catégorie des traces d'accès : sa durée **est** le réglage `acces_trace_mois`, seul lu par la purge.
pub const CATEGORIE_TRACES: &str = "acc.trace";

/// Une tâche de nettoyage : le service appelé par le planificateur et une table qu'elle vide (elle donne la catégorie).
pub struct Tache {
    pub service: &'static str,
    pub table: &'static str,
}

const fn t(service: &'static str, table: &'static str) -> Tache {
    Tache { service, table }
}

pub const TACHES: &[Tache] = &[
    t("acces_purger_a", "acc_trace"),
    t("discipline_effacement_tache", "ent_dis_sanction"),
    t("purger_demandes_partout", "ent_dem_demande"),
    t("purger_operations_appel_partout", "ent_appel_operation"),
    t("purger_remplacements_echus", "ent_rsv_demande"),
    t("purger_echeances", "ent_absp_piece"),
    t("purger_listes_crous", "ent_postbac_liste_crous"),
    t("visio_purger_tous_etablissements", "ent_visio_participation"),
    t("purger_accueil_public", "ent_rdv_insc"),
    t("purger_accueil_public", "ent_po_visite"),
    t("purger_accueil_public", "ent_inv_evenement"),
    t("col_purger_tache", "ent_col_conv"),
    t("col_purger_tache", "ent_msg_groupe"),
    t("regles_journal_purger_partout", "ent_auto_regle_execution"),
    t("purger_pieces_messagerie_refusees_tache", "ent_msg_piece"),
    t("purger_objets_pieces_infectees_tache", "ent_doc_piece"),
    t("purger_pieces_non_aboutis_tache", "ent_inscription_piece"),
    t("cg_courriels_purger_tache", "ent_cg_courriel_recu"),
    t("droits_extraits_purger_tache", "rgp_extrait_fichier"),
    t("droits_destruction_pieces_tache", "rgp_demande_identite"),
    t("ia_conversations_purger_tous", "ent_ia_conversation"),
    t("brouillon_purger_tous", "ent_brouillon_action"),
    t("reprise_essais_purger_tous", "ent_repf_ligne"),
    t("ia_journal_purger_tous", "ent_ia_journal"),
    t("accueil_tache", "ent_accueil_visite"),
    t("espaces_tache_tous_etablissements", "ent_espace_element"),
    t("passages_quotidiens", "ent_sortie_argent_export"),
    t("stages_purge_tache", "ent_entreprise_contact"),
    t("purge_expired_sessions", "ent_session"),
    t("purge_expired_password_resets", "ent_password_reset"),
    t("purger_recuperations_passkey", "ent_recuperation_passkey"),
    t("purger_changements_email", "ent_email_change"),
];

/// Tâches qui n'effacent aucune donnée de personne : journal des passages, clés d'idempotence (24 heures).
#[cfg(test)]
const SANS_DONNEE_PERSONNELLE: &[&str] = &["purger_passages_taches", "idem_purger"];

/// Ce que la purge des traces d'accès applique aujourd'hui, et ce qui s'appliquera ensuite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DureeTraces {
    /// `acc_trace_mois_retenus` : la règle que lisent le service de purge et la base.
    pub appliquee: i32,
    /// Le réglage de l'établissement ; plus court que `appliquee` pendant les 30 jours qui suivent un raccourcissement.
    pub reglee: i32,
    /// Quand la durée réglée remplacera la durée appliquée.
    pub change_le: Option<DateTime<Utc>>,
}

/// Durées réellement appliquées dans un établissement.
#[derive(Clone, Debug)]
pub struct DureesAppliquees {
    pub traces: DureeTraces,
    /// (catégorie, phrase affichée).
    pub nettoyages: Vec<(&'static str, String)>,
}

impl DureesAppliquees {
    pub fn de(&self, categorie: &str) -> Vec<String> {
        self.nettoyages
            .iter()
            .filter(|(c, _)| *c == categorie)
            .map(|(_, p)| p.clone())
            .collect()
    }
}

fn mois(n: i32) -> String {
    match n {
        12 => "1 an".into(),
        n if n > 12 && n % 12 == 0 => format!("{} ans", n / 12),
        n => format!("{n} mois"),
    }
}

fn jours(n: i64) -> String {
    match n {
        0 => "dès leur détection".into(),
        1 => "après 1 jour".into(),
        n => format!("après {n} jours"),
    }
}

/// Durée appliquée aux traces d'accès : la base répond avec la fonction que la purge utilise.
pub(crate) async fn duree_traces_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<DureeTraces, EntDbError> {
    let (appliquee, reglee, change_le): (i32, i32, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT public.acc_trace_mois_retenus($1),
                COALESCE((SELECT acces_trace_mois FROM rgp_reglage WHERE etablissement_id = $1), 12),
                (SELECT max(j.le) + interval '30 days' FROM rgp_reglage_journal j
                  WHERE j.etablissement_id = $1 AND j.reglage = 'acces_trace_mois' AND j.le > now() - interval '30 days'
                    AND j.ancienne_valeur ~ '^[0-9]{1,3}$'
                    AND j.ancienne_valeur::int > COALESCE((SELECT acces_trace_mois FROM rgp_reglage WHERE etablissement_id = $1), 12))",
    )
    .bind(etab)
    .fetch_one(&mut *c)
    .await?;
    Ok(DureeTraces {
        appliquee,
        reglee,
        change_le: change_le.filter(|_| appliquee != reglee),
    })
}

/// Lit les réglages que les tâches appliquent.
pub(crate) async fn durees_appliquees_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<DureesAppliquees, EntDbError> {
    let traces = duree_traces_tx(c, etab).await?;
    // Les valeurs par défaut sont celles que chaque tâche prend sans ligne de réglage.
    let (sst, rsv, absp_jours, absp_annees, rdv, portes, invitations): (i32, i32, i32, i32, i32, i32, i32) = sqlx::query_as(
        "SELECT COALESCE((SELECT conservation_mois FROM ent_dem_sst_reglage WHERE etablissement_id = $1), 60)::int,
                COALESCE((SELECT annees_apres FROM ent_rsv_reglage WHERE etablissement_id = $1), 1)::int,
                COALESCE((SELECT purge_piece_etat_jours FROM ent_absp_param WHERE etablissement_id = $1), 30)::int,
                COALESCE((SELECT purge_piece_ogec_annees FROM ent_absp_param WHERE etablissement_id = $1), 3)::int,
                COALESCE((SELECT max(conservation_mois) FROM ent_rdv_insc_direction WHERE etablissement_id = $1), 12)::int,
                COALESCE((SELECT max(conservation_mois) FROM ent_po_edition WHERE etablissement_id = $1), 12)::int,
                COALESCE((SELECT max(conservation_mois) FROM ent_inv_evenement WHERE etablissement_id = $1), 6)::int",
    )
    .bind(etab)
    .fetch_one(&mut *c)
    .await?;
    let (collegues, extrait, ia, contacts_stage): (i32, i32, i32, i32) = sqlx::query_as(
        "SELECT COALESCE((SELECT conservation_mois FROM ent_col_reglage WHERE etablissement_id = $1), 12)::int,
                COALESCE((SELECT extrait_disponible_jours FROM rgp_reglage WHERE etablissement_id = $1), 7)::int,
                COALESCE((SELECT conservation_jours FROM ent_ia_reglage WHERE etablissement_id = $1), 30)::int,
                COALESCE((SELECT conservation_contacts_annees FROM ent_stage_parametre WHERE etablissement_id = $1), 3)::int",
    )
    .bind(etab)
    .fetch_one(&mut *c)
    .await?;
    let (infectees, rejetees) = crate::msg_m5::retention_pieces_msg_depuis_env();
    let courriels_rejetes: i32 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT jours_conservation_rejetes FROM ent_cg_reception_reglage WHERE etablissement_id = $1), 30)::int",
    )
    .bind(etab)
    .fetch_one(&mut *c)
    .await?;
    let demandes: Vec<i32> = crate::demandes::NATURES
        .iter()
        .filter_map(|n| n.conservation.duree_mois())
        .map(|m| i32::try_from(m).unwrap_or(i32::MAX))
        .collect();
    let bornes_demandes = match (demandes.iter().min(), demandes.iter().max()) {
        (Some(a), Some(b)) if a != b => format!(
            "de {} à {} après leur clôture, selon leur nature",
            mois(*a),
            mois(*b)
        ),
        (Some(a), _) => format!("{} après leur clôture", mois(*a)),
        _ => "aucun effacement".into(),
    };
    let nettoyages = TACHES
        .iter()
        .filter_map(|x| {
            let phrase = match x.table {
                "acc_trace" => format!("Traces d'accès : {}, chaque mois", mois(traces.appliquee)),
                "ent_dis_sanction" => "Sanctions : à la date fixée par le code de l'éducation (R511-13), calculée au prononcé".into(),
                "ent_dem_demande" => format!(
                    "Demandes internes : {bornes_demandes} ; registre santé et sécurité : {}",
                    mois(sst)
                ),
                "ent_rsv_demande" => format!(
                    "Demandes de remplacement de surveillants : {rsv} an(s) après la fin de l'année scolaire"
                ),
                "ent_absp_piece" => format!(
                    "Justificatifs d'absence du personnel : {absp_jours} jours après la transmission au rectorat (agents de l'État), \
                     {absp_annees} an(s) après la fin de l'année (salariés de l'OGEC)"
                ),
                "ent_appel_operation" => format!(
                    "Gestes d'appel faits sans réseau : {} après leur réception",
                    mois(crate::assiduite_as10::CONSERVATION_OPERATIONS_MOIS)
                ),
                "ent_rdv_insc" => format!("Rendez-vous d'inscription : {} après le rendez-vous", mois(rdv)),
                "ent_po_visite" => format!("Visiteurs des portes ouvertes : {} après la journée", mois(portes)),
                "ent_inv_evenement" => format!("Invitations aux événements : {} après l'événement", mois(invitations)),
                "ent_col_conv" => format!("Messages entre collègues : {}", mois(collegues)),
                "ent_msg_piece" => format!(
                    "Pièces jointes refusées : infectées, {} ; rejetées, {}",
                    jours(infectees),
                    jours(rejetees)
                ),
                "ent_cg_courriel_recu" => format!(
                    "Courriels de factures rejetés : fichier détruit {}",
                    jours(i64::from(courriels_rejetes))
                ),
                "ent_doc_piece" => format!(
                    "Pièces justificatives infectées : {}",
                    jours(crate::documents_pieces_taches::retention_infectees_depuis_env())
                ),
                "ent_inscription_piece" => format!(
                    "Fichiers des dossiers d'inscription non aboutis : {}",
                    jours(crate::inscriptions_pieces::PURGE_NON_ABOUTIS_JOURS)
                ),
                "rgp_extrait_fichier" => format!("Extraits remis aux personnes : {}", jours(i64::from(extrait))),
                "rgp_demande_identite" => "Pièces d'identité des demandes de droits : à la clôture de la demande".into(),
                "ent_ia_conversation" => format!(
                    "Conversations avec l'assistant : {}",
                    jours(i64::from(ia.clamp(1, 30)))
                ),
                "ent_brouillon_action" => "Actions proposées par l'assistant et jamais confirmées : à leur expiration".into(),
                "ent_repf_ligne" => format!(
                    "Reprise d'un ancien logiciel, essais jamais repris et lignes écartées : {}",
                    jours(crate::reprise_fichiers::ESSAI_CONSERVE_JOURS)
                ),
                "ent_ia_journal" => "Journal de l'assistant : détail nominatif effacé après un an".into(),
                "ent_accueil_visite" => format!(
                    "Visiteurs inscrits à l'accueil : noms effacés après {} mois",
                    crate::accueil_ac0::ANONYMISATION_MOIS
                ),
                "ent_espace_element" => format!(
                    "Fichiers mis à la corbeille d'un espace : {}",
                    jours(crate::espaces::CORBEILLE_JOURS)
                ),
                "ent_sortie_argent_export" => format!(
                    "Fichiers d'export de l'argent des sorties : {}",
                    jours(crate::voyages_argent_repo::EXPORT_CONSERVATION_JOURS)
                ),
                "ent_entreprise_contact" => format!(
                    "Stages : coordonnées des contacts d'entreprise effacées après {contacts_stage} an(s) sans stage ; \
                     offres échues sans stage, 1 an ; liens des tuteurs, 30 jours après leur échéance"
                ),
                "ent_session" => "Connexions et liens de sécurité : à leur expiration, 30 jours plus tard au plus".into(),
                // Mêmes données que les connexions : une seule phrase.
                _ => return None,
            };
            Some((categorie_de_nom(x.table)?, phrase))
        })
        .collect();
    Ok(DureesAppliquees { traces, nettoyages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conservation::categorie;
    use std::collections::BTreeSet;

    /// Les services de nettoyage appelés par le planificateur.
    fn appels(source: &str) -> BTreeSet<String> {
        source
            .split("ent.")
            .skip(1)
            .filter_map(|s| {
                let nom: String = s
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                ["purg", "effacement", "destruction"]
                    .iter()
                    .any(|m| nom.contains(m))
                    .then_some(nom)
            })
            .collect()
    }

    #[test]
    fn aucune_purge_du_planificateur_n_echappe_a_la_page_des_durees() {
        // Les appels sur plusieurs lignes (`ent\n    .purger…`) se lisent sans les blancs.
        let source: String = [
            include_str!("../../ent-api/src/taches.rs"),
            include_str!("../../ent-api/src/purge.rs"),
        ]
        .concat()
        .split_whitespace()
        .collect();
        let trouves = appels(&source);
        assert!(trouves.len() >= 15, "{trouves:?}");
        let connus: BTreeSet<&str> = TACHES
            .iter()
            .map(|x| x.service)
            .chain(SANS_DONNEE_PERSONNELLE.iter().copied())
            .collect();
        let oubliees: Vec<_> = trouves
            .iter()
            .filter(|n| !connus.contains(n.as_str()))
            .collect();
        assert!(
            oubliees.is_empty(),
            "purges absentes de conservation_nettoyages::TACHES : {oubliees:?}"
        );
        for x in TACHES {
            assert!(
                source.contains(x.service),
                "{} n'est plus appelée",
                x.service
            );
        }
    }

    #[test]
    fn chaque_tache_a_une_categorie_du_catalogue() {
        for x in TACHES {
            let c =
                categorie_de_nom(x.table).unwrap_or_else(|| panic!("table inconnue : {}", x.table));
            assert!(categorie(c).is_some(), "{c}");
        }
        assert_eq!(categorie_de_nom("acc_trace"), Some(CATEGORIE_TRACES));
    }
}
