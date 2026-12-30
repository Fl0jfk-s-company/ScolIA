//! Socle 14, lot AC3 « sortie anticipée » contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`,
//! scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC13 remise hors fin de journée : situation « sortie anticipée », une seule fois, jamais en fin de journée | `situation_creee_selon_le_motif` |
//! | R-AC13 texte fixe de l'avis, jamais de nom | `texte_fixe_sans_nom` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{TimeZone, Utc};
use ent_types::accueil::*;
use uuid::Uuid;

const ACC: &str = "accueil";

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 14, 0, 0).unwrap()
}

async fn nb_situations(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_asd_situation WHERE etablissement_id = $1 AND eleve_id = $2 \
           AND nature = 'sortie_anticipee' AND origine_ref_type = 'accueil_remise'",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn situation_creee_selon_le_motif() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(cast.parent_lea.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let avant = nb_situations(&ent, etab, eleve).await;
    let saisie = |motif: &str| RemiseSaisieDto {
        eleve_id: eleve,
        personne_id: personne,
        motif: motif.into(),
        piece_verifiee: true,
    };
    ent.remettre_eleve_a(etab, acc, ACC, &saisie("fin_de_journee"), t())
        .await
        .unwrap();
    assert_eq!(
        nb_situations(&ent, etab, eleve).await,
        avant,
        "fin de journée : aucune situation"
    );
    ent.remettre_eleve_a(etab, acc, ACC, &saisie("maladie_famille"), t())
        .await
        .unwrap();
    assert_eq!(
        nb_situations(&ent, etab, eleve).await,
        avant + 1,
        "sortie anticipée : une situation"
    );
    let (jour, heure): (chrono::NaiveDate, Option<chrono::NaiveTime>) = sqlx::query_as(
        "SELECT debut_jour, debut_heure FROM ent_asd_situation WHERE etablissement_id = $1 AND eleve_id = $2 \
           AND origine_ref_type = 'accueil_remise' ORDER BY cree_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(jour.to_string(), "2026-03-10");
    assert!(heure.is_some(), "heure locale de la sortie renseignée");
}

#[test]
fn texte_fixe_sans_nom() {
    use crate::accueil_ac3::{CORPS_SORTIE, TITRE_SORTIE};
    assert!(!CORPS_SORTIE.is_empty() && !TITRE_SORTIE.is_empty());
    assert!(
        !CORPS_SORTIE.contains('{'),
        "texte fixe, aucun gabarit de nom"
    );
}

#[tokio::test]
async fn avis_de_sortie_coupe_par_l_etablissement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(cast.parent_lea.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let saisie = RemiseSaisieDto {
        eleve_id: eleve,
        personne_id: personne,
        motif: "maladie_famille".into(),
        piece_verifiee: true,
    };
    for actif in [false, true] {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, 'accueil.avis_sortie', 'booleen', $2, 1, 14)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_booleen = $2",
        )
        .bind(etab)
        .bind(actif)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        // L'avis n'a plus de sens au-delà de 2 h : la remise se fait à l'instant présent.
        ent.remettre_eleve_a(etab, acc, ACC, &saisie, Utc::now())
            .await
            .unwrap();
        ent.distributeur(crate::outbox::ConfigDistribution {
            taille_lot: 200,
            max_tentatives: 3,
            delai_base: std::time::Duration::ZERO,
            delai_max: std::time::Duration::ZERO,
            intervalle: std::time::Duration::from_millis(20),
            etablissement: Some(etab),
        })
        .distribuer_tout()
        .await
        .unwrap();
        let avis: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'accueil_sortie'",
        )
        .bind(etab)
        .bind(cast.parent_lea.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        assert_eq!(avis > 0, actif, "avis de sortie, réglage {actif}");
    }
}
