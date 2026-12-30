//! Socle 14, lot AC4 « mise en sûreté » contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`,
//! scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC14 une alerte ouverte à la fois, levée une fois, jamais supprimée | `alerte_unique_levee_une_fois` |
//! | R-AC15/16 qui est là, pointage, à chercher | `presents_et_pointage` |
//! | Droits et refus de forme | `droits_et_refus_de_forme` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{TimeZone, Utc};
use ent_types::accueil::*;
use uuid::Uuid;

const ACC: &str = "accueil";

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 9, 0, 0).unwrap()
}

fn saisie(kind: &str, exercice: bool) -> AlerteSaisieDto {
    AlerteSaisieDto {
        kind: kind.into(),
        exercice,
    }
}

/// Lève une éventuelle alerte laissée par un autre test du même établissement.
async fn nettoyer(ent: &PgEnt, etab: Uuid, acteur: Uuid) {
    if let Some(a) = ent.alerte_ouverte_a(etab, acteur, ACC).await.unwrap() {
        ent.lever_alerte_a(etab, acteur, ACC, a.id, t())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn alerte_unique_levee_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    nettoyer(&ent, etab, acc).await;
    let a = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("incendie", true), t())
        .await
        .unwrap();
    assert!(a.exercice && a.levee_le.is_none());
    let deux = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("intrusion", false), t())
        .await;
    assert!(
        matches!(deux, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "une seule alerte ouverte"
    );
    assert_eq!(
        ent.alerte_ouverte_a(etab, acc, ACC)
            .await
            .unwrap()
            .unwrap()
            .id,
        a.id
    );
    let levee = ent
        .lever_alerte_a(etab, acc, ACC, a.id, t() + chrono::Duration::minutes(10))
        .await
        .unwrap();
    assert!(levee.levee_le.is_some());
    let encore = ent.lever_alerte_a(etab, acc, ACC, a.id, t()).await;
    assert!(
        matches!(encore, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "levée une seule fois"
    );
    assert!(ent
        .alerte_ouverte_a(etab, acc, ACC)
        .await
        .unwrap()
        .is_none());
    // Jamais supprimée, jamais rouverte.
    assert!(sqlx::query("DELETE FROM ent_accueil_alerte WHERE id = $1")
        .bind(a.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query(
        "UPDATE ent_accueil_alerte SET levee_le = NULL, levee_par = NULL WHERE id = $1"
    )
    .bind(a.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Une nouvelle alerte est possible une fois la précédente levée.
    let b = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("confinement", true), t())
        .await
        .unwrap();
    ent.lever_alerte_a(etab, acc, ACC, b.id, t()).await.unwrap();
}

#[tokio::test]
async fn presents_et_pointage() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, eleve) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    nettoyer(&ent, etab, acc).await;
    let sans = ent.presents_alerte_a(etab, acc, ACC, t()).await;
    assert!(
        matches!(sans, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "aucune alerte ouverte"
    );
    let a = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("evacuation", true), t())
        .await
        .unwrap();
    let p = ent.presents_alerte_a(etab, acc, ACC, t()).await.unwrap();
    assert_eq!(p.alerte.id, a.id);
    ent.pointer_eleve_alerte_a(
        etab,
        acc,
        ACC,
        &PointageSaisieDto {
            eleve_id: eleve,
            statut: "manquant".into(),
        },
        t(),
    )
    .await
    .unwrap();
    let p = ent.presents_alerte_a(etab, acc, ACC, t()).await.unwrap();
    assert!(
        p.a_chercher.contains(&eleve),
        "pointé manquant : à chercher"
    );
    ent.pointer_eleve_alerte_a(
        etab,
        acc,
        ACC,
        &PointageSaisieDto {
            eleve_id: eleve,
            statut: "en_securite".into(),
        },
        t() + chrono::Duration::minutes(1),
    )
    .await
    .unwrap();
    let p = ent
        .presents_alerte_a(etab, acc, ACC, t() + chrono::Duration::minutes(2))
        .await
        .unwrap();
    assert!(
        !p.a_chercher.contains(&eleve),
        "le dernier pointage l'emporte"
    );
    assert!(p.en_securite >= 1);
    ent.lever_alerte_a(etab, acc, ACC, a.id, t()).await.unwrap();
}

#[tokio::test]
async fn droits_et_refus_de_forme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    nettoyer(&ent, etab, acc).await;
    let r = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("meteorite", false), t())
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let r = ent
        .declencher_alerte_a(
            etab,
            cast.parent_lea.user_id,
            "parent",
            &saisie("incendie", true),
            t(),
        )
        .await;
    assert!(r.is_err(), "un parent ne déclenche pas d'alerte");
    let a = ent
        .declencher_alerte_a(etab, acc, ACC, &saisie("incendie", true), t())
        .await
        .unwrap();
    let r = ent
        .pointer_eleve_alerte_a(
            etab,
            acc,
            ACC,
            &PointageSaisieDto {
                eleve_id: Uuid::new_v4(),
                statut: "en_securite".into(),
            },
            t(),
        )
        .await;
    assert!(r.is_err(), "élève inconnu");
    let r = ent
        .pointer_eleve_alerte_a(
            etab,
            acc,
            ACC,
            &PointageSaisieDto {
                eleve_id: cast.eleve_lea_id,
                statut: "peut-etre".into(),
            },
            t(),
        )
        .await;
    assert!(matches!(
        r,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    ent.lever_alerte_a(etab, acc, ACC, a.id, t()).await.unwrap();
}
