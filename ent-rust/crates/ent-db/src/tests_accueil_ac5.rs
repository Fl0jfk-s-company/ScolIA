//! Socle 14, lot AC5 contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`, scénarios ignorés en local.
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC23/24 un compte rendu par alerte levée, figé après validation, actions « faites » une fois | `compte_rendu_puis_validation` |
//! | R-AC25 rappels et périodicité réglable, droits | `rappels_reglage_et_droits` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::accueil::*;
use ent_types::accueil_securite::*;
use uuid::Uuid;

const ACC: &str = "accueil";
const DIR: &str = "direction";

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 11, 9, 0, 0).unwrap()
}

/// Déclenche et lève un exercice (lève d'abord une alerte laissée par un autre test).
async fn exercice_leve(ent: &PgEnt, etab: Uuid, acteur: Uuid) -> Uuid {
    if let Some(a) = ent.alerte_ouverte_a(etab, acteur, ACC).await.unwrap() {
        ent.lever_alerte_a(etab, acteur, ACC, a.id, t())
            .await
            .unwrap();
    }
    let saisie = AlerteSaisieDto {
        kind: "incendie".into(),
        exercice: true,
    };
    let a = ent
        .declencher_alerte_a(etab, acteur, ACC, &saisie, t())
        .await
        .unwrap();
    ent.lever_alerte_a(etab, acteur, ACC, a.id, t() + chrono::Duration::minutes(8))
        .await
        .unwrap();
    a.id
}

#[tokio::test]
async fn compte_rendu_puis_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    let alerte = exercice_leve(&ent, etab, acc).await;
    let brouillon = ent
        .compte_rendu_alerte_a(etab, acc, ACC, alerte, t())
        .await
        .unwrap();
    assert!(brouillon.id.is_none());
    assert_eq!(brouillon.duree_minutes, Some(8));
    let sans = ent
        .valider_compte_rendu_a(etab, acc, DIR, alerte, t())
        .await;
    assert!(sans.is_err(), "rien à valider");
    let saisie = CompteRenduSaisieDto {
        observations: "Porte nord bloquée.".into(),
        duree_minutes: Some(8),
        actions: vec![ActionSaisieDto {
            libelle: "Réparer la porte".into(),
            responsable: "Intendance".into(),
            echeance: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
        }],
    };
    let cr = ent
        .enregistrer_compte_rendu_a(etab, acc, ACC, alerte, &saisie, t())
        .await
        .unwrap();
    let action = cr.actions[0].id;
    let tot = ent
        .marquer_action_securite_faite_a(etab, acc, ACC, action, t())
        .await;
    assert!(
        matches!(tot, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "pas avant validation"
    );
    let refus = ent
        .valider_compte_rendu_a(etab, acc, ACC, alerte, t())
        .await;
    assert!(refus.is_err(), "l'accueil ne valide pas");
    let valide = ent
        .valider_compte_rendu_a(etab, acc, DIR, alerte, t())
        .await
        .unwrap();
    assert!(valide.valide_le.is_some());
    let encore = ent
        .enregistrer_compte_rendu_a(etab, acc, ACC, alerte, &saisie, t())
        .await;
    assert!(
        matches!(encore, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "figé"
    );
    let id = valide.id.unwrap();
    assert!(
        sqlx::query("UPDATE ent_accueil_compte_rendu SET observations = 'x' WHERE id = $1")
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_accueil_compte_rendu_action WHERE id = $1")
            .bind(action)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    ent.marquer_action_securite_faite_a(etab, acc, ACC, action, t())
        .await
        .unwrap();
    let deux = ent
        .marquer_action_securite_faite_a(etab, acc, ACC, action, t())
        .await;
    assert!(matches!(
        deux,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
}

#[tokio::test]
async fn rappels_reglage_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    exercice_leve(&ent, etab, acc).await;
    let reglage = FrequenceSaisieDto {
        kind: "incendie".into(),
        frequence_mois: 3,
    };
    assert!(ent
        .regler_frequence_exercice_a(etab, acc, ACC, &reglage, t())
        .await
        .is_err());
    ent.regler_frequence_exercice_a(etab, acc, DIR, &reglage, t())
        .await
        .unwrap();
    let r = ent.registre_securite_a(etab, acc, ACC, t()).await.unwrap();
    let incendie = r.rappels.iter().find(|x| x.kind == "incendie").unwrap();
    assert_eq!(incendie.frequence_mois, 3);
    assert!(!incendie.par_defaut && incendie.dernier_exercice.is_some());
    assert!(!r.peut_valider);
    assert!(ent
        .registre_securite_a(etab, cast.parent_lea.user_id, "parent", t())
        .await
        .is_err());
}
