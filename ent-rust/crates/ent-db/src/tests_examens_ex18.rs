//! Socle 38 examens, lot EX18 : isolation par établissement de **toutes** les tables `ent_exa_*` (E12).
//!
//! La RLS est posée par chaque migration (`ent_rls_poser`) ; ce lot la **vérifie** pour l'ensemble des tables d'examens, avec
//! un rôle applicatif non propriétaire, sans BYPASSRLS, en mode strict (même mécanique que `tests_rls_lots`) :
//! - la liste des tables est **lue dans les migrations 2760 à 2778** et comparée à celle de la base : une table d'examens
//!   ajoutée sans RLS (ou absente de la liste) fait échouer le test ;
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

/// Tables `ent_exa_*` créées par les migrations 2760 à 2778.
fn tables_des_migrations() -> BTreeSet<String> {
    let dossier = format!("{}/../../migrations", env!("CARGO_MANIFEST_DIR"));
    let mut tables = BTreeSet::new();
    for entree in std::fs::read_dir(dossier).expect("dossier des migrations").flatten() {
        let nom = entree.file_name().to_string_lossy().into_owned();
        let numero: u32 = nom.split('_').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        if !(2760..=2778).contains(&numero) {
            continue;
        }
        let sql = std::fs::read_to_string(entree.path()).expect("migration");
        for morceau in sql.split("CREATE TABLE IF NOT EXISTS public.").skip(1) {
            let t: String = morceau.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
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
    assert_eq!(des_migrations.len(), 60, "60 tables d'examens attendues (2760 à 2775)");
    // Les tables de la base, sans RLS ou non listées, sont détectées dans les deux sens.
    let en_base: Vec<(String,)> = sqlx::query_as(
        "SELECT relname::text FROM pg_class WHERE relnamespace = 'public'::regnamespace AND relkind = 'r' \
         AND relname LIKE 'ent\\_exa\\_%' ORDER BY 1",
    )
    .fetch_all(&e.admin)
    .await
    .unwrap();
    let en_base: BTreeSet<String> = en_base.into_iter().map(|(t,)| t).collect();
    assert_eq!(en_base, des_migrations, "tables ent_exa_* de la base contre celles des migrations 2760 à 2778");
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
