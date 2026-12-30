//! Socle 38 examens, lot EX18 : isolation par établissement de **toutes** les tables `ent_exa_*` (E12).
//!
//! La RLS est posée par chaque migration (`ent_rls_poser`) ; ce lot la **vérifie** pour l'ensemble des tables d'examens, avec
//! un rôle applicatif non propriétaire, sans BYPASSRLS, en mode strict (même mécanique que `tests_rls_lots`) :
//! - la liste des tables est **lue dans les migrations 2760 à 2778, 8351, 8353 et 8355** et comparée à celle de la base : une table d'examens
//!   ajoutée sans RLS (ou créée hors de ces migrations) fait échouer le test ; les tables connues sont nommées (`TABLES_ATTENDUES`) ;
//! - pour chaque table : RLS activée et forcée, politique `ent_rls_etablissement`, lecture sous un établissement inconnu ou sans
//!   contexte : 0 ligne, sous le propriétaire : exactement ses lignes ;
//! - sur une table réelle (`ent_exa_indisponibilite`), lecture, UPDATE et DELETE sans filtre n'atteignent que l'établissement du
//!   contexte, et l'écriture d'une ligne d'un autre établissement est refusée (`42501`).
//!
//! Sans `ENT_DATABASE_URL` (hors CI), les scénarios sont ignorés. Les numéros 2776 et 2777 sont réservés à la conception
//! (`exa_acces_mesure`, `exa_sujet_alerte`, `exa_ceremonie_tentative`, `exa_session_mode`, `exa_contestation`) : aucune
//! de ces tables n'existe ; si l'une est créée, ce test l'exige sous RLS.

use super::tests_rls_lots::{preparer, verifier_isolation_concrete, verifier_tables};
use std::collections::BTreeSet;

/// Tables d'examens connues : chacune doit rester présente (et donc vérifiée). Une nouvelle table s'y ajoute sans changer de total.
const TABLES_ATTENDUES: &[&str] = &[
    "ent_exa_amenagement_decision",
    "ent_exa_amenagement_lecture",
    "ent_exa_amenagement_mesure",
    "ent_exa_anonymat_levee",
    "ent_exa_calendrier_date",
    "ent_exa_campagne",
    "ent_exa_campagne_eleve",
    "ent_exa_candidat",
    "ent_exa_ccf_critere",
    "ent_exa_ccf_evaluateur",
    "ent_exa_ccf_evaluation",
    "ent_exa_ccf_evaluation_critere",
    "ent_exa_ccf_habilitation",
    "ent_exa_ccf_pv_signature",
    "ent_exa_ccf_situation",
    "ent_exa_centre_bordereau",
    "ent_exa_centre_candidat",
    "ent_exa_centre_ouverture",
    "ent_exa_centre_reception",
    "ent_exa_centre_surveillant",
    "ent_exa_ceremonie",
    "ent_exa_ceremonie_invite",
    "ent_exa_ceremonie_opposition",
    "ent_exa_certification_attestation",
    "ent_exa_certification_passage",
    "ent_exa_certification_ref",
    "ent_exa_copie",
    "ent_exa_diplome",
    "ent_exa_echange",
    "ent_exa_emargement",
    "ent_exa_epreuve",
    "ent_exa_epreuve_commune",
    "ent_exa_epreuve_public",
    "ent_exa_fraude",
    "ent_exa_fraude_signature",
    "ent_exa_fraude_temoin",
    "ent_exa_incident",
    "ent_exa_indisponibilite",
    "ent_exa_inscription",
    "ent_exa_inscription_confirmation",
    "ent_exa_inscription_correction",
    "ent_exa_inscription_option",
    "ent_exa_inscription_signature",
    "ent_exa_mesure_application",
    "ent_exa_mesure_ref",
    "ent_exa_oral_jury",
    "ent_exa_oral_jury_membre",
    "ent_exa_oral_note",
    "ent_exa_oral_note_critere",
    "ent_exa_oral_passage",
    "ent_exa_oral_question",
    "ent_exa_oral_sujet",
    "ent_exa_place",
    "ent_exa_purge_rapport",
    "ent_exa_regle",
    "ent_exa_resultat_officiel",
    "ent_exa_salle",
    "ent_exa_session",
    "ent_exa_sujet",
    "ent_exa_sujet_acces",
    "ent_exa_sujet_auteur",
    "ent_exa_sujet_impression",
    "ent_exa_surveillance",
    "ent_exa_voisin_separe",
];

/// Tables `ent_exa_*` créées par les migrations 2760 à 2778, 8351, 8353 et 8355.
fn tables_des_migrations() -> BTreeSet<String> {
    let dossier = format!("{}/../../migrations", env!("CARGO_MANIFEST_DIR"));
    let mut tables = BTreeSet::new();
    for entree in std::fs::read_dir(dossier)
        .expect("dossier des migrations")
        .flatten()
    {
        let nom = entree.file_name().to_string_lossy().into_owned();
        let numero: u32 = nom
            .split('_')
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        if !(2760..=2778).contains(&numero) && ![8351, 8353, 8355].contains(&numero) {
            continue;
        }
        let sql = std::fs::read_to_string(entree.path()).expect("migration");
        for morceau in sql.split("CREATE TABLE IF NOT EXISTS public.").skip(1) {
            let t: String = morceau
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if t.starts_with("ent_exa_") {
                tables.insert(t);
            }
        }
    }
    tables
}

#[tokio::test]
async fn ex18_toutes_les_tables_d_examens_sont_isolees() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let des_migrations = tables_des_migrations();
    let absentes: Vec<&str> = TABLES_ATTENDUES
        .iter()
        .copied()
        .filter(|t| !des_migrations.contains(*t))
        .collect();
    assert!(absentes.is_empty(), "tables d'examens attendues, absentes des migrations 2760 à 2778, 8351, 8353 et 8355 : {absentes:?}");
    // Les tables de la base, sans RLS ou non listées, sont détectées dans les deux sens.
    let en_base: Vec<(String,)> = sqlx::query_as(
        "SELECT relname::text FROM pg_class WHERE relnamespace = 'public'::regnamespace AND relkind = 'r' \
         AND relname LIKE 'ent\\_exa\\_%' ORDER BY 1",
    )
    .fetch_all(&e.admin)
    .await
    .unwrap();
    let en_base: BTreeSet<String> = en_base.into_iter().map(|(t,)| t).collect();
    assert_eq!(
        en_base, des_migrations,
        "tables ent_exa_* de la base contre celles des migrations 2760 à 2778, 8351, 8353 et 8355"
    );
    let tables: Vec<&str> = des_migrations.iter().map(String::as_str).collect();
    verifier_tables(&tables).await;
}

#[tokio::test]
async fn ex18_ecriture_croisee_refusee_sur_une_table_reelle() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Table sans garde de suppression (les sessions ne se suppriment pas : `ent_exa_session_garde_trg`).
    verifier_isolation_concrete(&e, "ent_exa_indisponibilite", |id, etab, autre| {
        format!(
            "INSERT INTO ent_exa_indisponibilite (id, etablissement_id, user_id, du, au, declare_par) \
             VALUES ('{id}', '{etab}', '{autre}', now(), now() + interval '1 hour', '{autre}')"
        )
    })
    .await;
}
