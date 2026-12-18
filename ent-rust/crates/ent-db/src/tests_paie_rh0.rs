//! Socle 49, lot RH0 contre la base locale (feature `labo`) : la garde de schéma rejouée sur la base réellement migrée
//! (RHP-255), la nature d'absence codée (RHP-256, HD-04), aucun droit RH ni paie accordé par défaut ; sans
//! `ENT_DATABASE_URL`, scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | RHP-255 aucune colonne de rémunération, NIR, IBAN de salarié hors `ent_rh_*` / `ent_paie_*` / `ent_dsn_*` | `schema_reel_sans_colonne_de_paie_hors_brique` |
//! | RHP-256 / HD-04 nature codée, projection historique sans motif | `absences_nature_codee_et_projection_sans_motif` |
//! | droits RH et paie vides par défaut (D-017) | `aucun_droit_rh_ni_paie_dans_les_roles_du_labo` |

use crate::garde_paie_rh0::{colonne_sensible_paie, dans_la_brique, EXCEPTIONS};
use crate::tests_agenda_ag0::labo;

#[tokio::test]
async fn schema_reel_sans_colonne_de_paie_hors_brique() {
    let Some((ent, _)) = labo().await else { return };
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns WHERE table_schema = 'public'",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        colonnes.len() > 1000,
        "la base de labo n'est pas migrée ({})",
        colonnes.len()
    );
    let fautes: Vec<String> = colonnes
        .iter()
        .filter(|(t, c)| !dans_la_brique(t) && colonne_sensible_paie(c))
        .filter(|(t, c)| !EXCEPTIONS.iter().any(|(et, ec, _)| et == t && ec == c))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    assert!(
        fautes.is_empty(),
        "colonnes de paie hors de la brique (RHP-255) : {fautes:?}"
    );
}

#[tokio::test]
async fn absences_nature_codee_et_projection_sans_motif() {
    let Some((ent, _)) = labo().await else { return };
    let nature: Vec<(String,)> = sqlx::query_as(
        "SELECT column_name::text FROM information_schema.columns
          WHERE table_schema = 'public' AND table_name = 'ent_absp_absence' AND column_name IN ('nature_id', 'motif')",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        nature,
        vec![("nature_id".to_string(),)],
        "nature codée, pas de motif (HD-04)"
    );
    // La projection historique d'une absence du nouveau modèle ne porte jamais autre chose que « Absence ».
    let autres: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_absence_rh r JOIN ent_absp_absence a ON a.id = r.id WHERE r.motif <> 'Absence'",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        autres, 0,
        "motif libre dans la projection d'une absence codée (HD-01, HD-04)"
    );
}

#[tokio::test]
async fn aucun_droit_rh_ni_paie_dans_les_roles_du_labo() {
    let Some((ent, _)) = labo().await else { return };
    let n: i64 = sqlx::query_scalar(
        // Hors les rôles que les suites RH posent elles-mêmes (nom « rh-… », `tests_paie_rh1`) : les autres suites partagent la base.
        "SELECT count(*) FROM ent_role_droit d JOIN ent_role r ON r.id = d.role_id
          WHERE (d.action LIKE 'rh.%' OR d.action LIKE 'paie.%') AND r.nom NOT LIKE 'rh-%'",
    )
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        n, 0,
        "aucun rôle du jeu de labo ne détient de droit RH ou paie par défaut"
    );
}
