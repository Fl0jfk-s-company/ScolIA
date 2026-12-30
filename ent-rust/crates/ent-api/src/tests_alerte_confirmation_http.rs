//! Confirmation facultative d'une alerte **déjà partie** (urgence et mise en sûreté), en HTTP : bonne preuve journalisée
//! une seule fois, mauvaise preuve sans effet sur l'alerte, autre personne ou autre établissement refusés, trop tard.
//! Base locale de labo ; sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::tests_l3::{appel, etat, inscrire, url_locale, MDP};
use axum::http::StatusCode;
use chrono::{Duration, Utc};
use ent_types::accueil::AlerteSaisieDto;
use serde_json::{json, Value};
use uuid::Uuid;

/// Lignes du journal d'une action pour un établissement.
async fn journal(etab: Uuid, action: &str) -> i64 {
    let pool = sqlx::PgPool::connect(&url_locale().unwrap()).await.unwrap();
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = $2",
    )
    .bind(etab)
    .bind(action)
    .fetch_one(&pool)
    .await
    .unwrap()
}

fn confirmation(s: &str) -> Option<Value> {
    Some(json!({ "confirmation": s }))
}

#[tokio::test]
async fn alerte_de_mise_en_surete_confirmee_apres_l_envoi() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let autre = inscrire(&app, etab, "direction").await;
    let voisin = inscrire(&app, Uuid::new_v4(), "direction").await;

    let (st, a) = appel(
        &app,
        "POST",
        "/accueil/alerte",
        Some(&dir.jeton),
        Some(json!({"kind": "incendie", "exercice": true})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{a}");
    let id = a["id"].as_str().unwrap().to_string();
    let uri = format!("/accueil/alerte/{id}/confirmer");

    for jeton in [&autre.jeton, &voisin.jeton] {
        let (st, _) = appel(&app, "POST", &uri, Some(jeton), confirmation(MDP)).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "seul l'auteur confirme");
    }
    for mauvaise in [confirmation("faux mot de passe"), Some(json!({}))] {
        let (st, _) = appel(&app, "POST", &uri, Some(&dir.jeton), mauvaise).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    assert_eq!(journal(etab, "alerte_confirmee").await, 0);
    let (_, ouverte) = appel(&app, "GET", "/accueil/alerte", Some(&dir.jeton), None).await;
    assert_eq!(ouverte["id"], a["id"], "une preuve fausse ne défait rien");

    for _ in 0..2 {
        let (st, v) = appel(&app, "POST", &uri, Some(&dir.jeton), confirmation(MDP)).await;
        assert_eq!(st, StatusCode::NO_CONTENT, "{v}");
    }
    assert_eq!(journal(etab, "alerte_confirmee").await, 1);

    // Trop tard : une alerte déclenchée il y a plus de 30 minutes.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/accueil/alerte/{id}/lever"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let saisie = AlerteSaisieDto {
        kind: "incendie".into(),
        exercice: true,
    };
    let vieille = ent
        .declencher_alerte_a(
            etab,
            dir.id,
            "direction",
            &saisie,
            Utc::now() - Duration::minutes(31),
        )
        .await
        .unwrap();
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/accueil/alerte/{}/confirmer", vieille.id),
        Some(&dir.jeton),
        confirmation(MDP),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(journal(etab, "alerte_confirmee").await, 1);
}

#[tokio::test]
async fn alerte_d_urgence_confirmee_apres_l_envoi() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let autre = inscrire(&app, etab, "direction").await;
    let voisin = inscrire(&app, Uuid::new_v4(), "direction").await;

    let (st, ap) = appel(
        &app,
        "POST",
        "/notifications/urgence/preparer",
        Some(&dir.jeton),
        Some(json!({"modele": "confinement", "exercice": true})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{ap}");
    let (st, u) = appel(
        &app,
        "POST",
        "/notifications/urgence/declencher",
        Some(&dir.jeton),
        Some(json!({"preparation_id": ap["preparation_id"]})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{u}");
    let id = Uuid::parse_str(u["id"].as_str().unwrap()).unwrap();
    let uri = format!("/notifications/urgence/{id}/confirmer");

    for jeton in [&autre.jeton, &voisin.jeton] {
        let (st, _) = appel(&app, "POST", &uri, Some(jeton), confirmation(MDP)).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "seul l'auteur confirme");
    }
    let (st, _) = appel(
        &app,
        "POST",
        &uri,
        Some(&dir.jeton),
        confirmation("faux mot de passe"),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(journal(etab, "urgence_confirmee").await, 0);
    assert_eq!(journal(etab, "urgence_declenchee").await, 1);

    let trop_tard = ent
        .ntf_urgence_confirmer(
            etab,
            dir.id,
            "direction",
            id,
            Some(MDP),
            Utc::now() + Duration::minutes(31),
        )
        .await;
    assert!(matches!(
        trop_tard,
        Err(ent_db::EntDbError::ConflitDossier(_))
    ));

    for _ in 0..2 {
        let (st, v) = appel(&app, "POST", &uri, Some(&dir.jeton), confirmation(MDP)).await;
        assert_eq!(st, StatusCode::NO_CONTENT, "{v}");
    }
    assert_eq!(journal(etab, "urgence_confirmee").await, 1);
}
