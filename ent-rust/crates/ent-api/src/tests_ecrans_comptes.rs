//! Pages légales publiques et invitation groupée des comptes en attente (HTTP, base locale, messagerie à blanc).

use super::tests_l3::{appel, etat, inscrire, url_locale};
use axum::http::StatusCode;
use serde_json::{json, Value};
use uuid::Uuid;

#[tokio::test]
async fn les_mentions_sont_publiques_mais_seule_la_direction_les_regle() {
    let Some((s, _)) = etat().await else { return };
    let app = crate::app(s);
    let etab = Uuid::new_v4();
    let admin = inscrire(&app, etab, "admin").await;
    let parent = inscrire(&app, etab, "parent").await;
    let public = format!("/public/mentions?etablissement_id={etab}");

    let (st, _) = appel(&app, "GET", &public, None, None).await;
    assert_eq!(st, StatusCode::OK);
    let saisie = json!({"editeur_nom": "Association Test", "siret": "12345678901234", "version_attendue": 0});
    let (st, _) = appel(
        &app,
        "PUT",
        "/etablissement/mentions",
        Some(&parent.jeton),
        Some(saisie.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, r) = appel(
        &app,
        "PUT",
        "/etablissement/mentions",
        Some(&admin.jeton),
        Some(saisie.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert!(
        !r["manquants"].as_array().unwrap().is_empty(),
        "l'hébergeur manque encore : {r}"
    );
    // Version périmée : rien n'est écrasé.
    let (st, _) = appel(
        &app,
        "PUT",
        "/etablissement/mentions",
        Some(&admin.jeton),
        Some(saisie),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (_, p) = appel(&app, "GET", &public, None, None).await;
    assert!(p.to_string().contains("Association Test"), "{p}");
}

#[tokio::test]
async fn les_invitations_groupees_previennent_les_doublons_et_les_droits() {
    let Some((s, _)) = etat().await else { return };
    let base = sqlx::PgPool::connect(&url_locale().unwrap()).await.unwrap();
    let app = crate::app(s);
    let etab = Uuid::new_v4();
    let admin = inscrire(&app, etab, "admin").await;
    let prof = inscrire(&app, etab, "prof").await;
    let parent = inscrire(&app, etab, "parent").await;
    sqlx::query("UPDATE ent_user SET activation_attendue = true WHERE id = $1")
        .bind(parent.id)
        .execute(&base)
        .await
        .unwrap();
    // Le mot de passe posé à l'inscription de labo ne suffit pas à le dire activé : sa session, si.
    sqlx::query("DELETE FROM ent_session WHERE user_id = $1")
        .bind(parent.id)
        .execute(&base)
        .await
        .unwrap();

    let (st, _) = appel(
        &app,
        "GET",
        "/comptes/invitations/attente",
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, a) = appel(
        &app,
        "GET",
        "/comptes/invitations/attente",
        Some(&admin.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{a}");
    let ligne = a["lignes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == Value::String(parent.id.to_string()))
        .unwrap_or_else(|| panic!("le parent jamais activé doit être listé : {a}"));
    assert_eq!(ligne["etat"], "a_envoyer");

    let demande = json!({"comptes": [parent.id], "eleves": []});
    let (st, r) = appel(
        &app,
        "POST",
        "/comptes/invitations/envoyer",
        Some(&admin.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r[0]["resultat"], "envoyee", "{r}");
    let (_, r) = appel(
        &app,
        "POST",
        "/comptes/invitations/envoyer",
        Some(&admin.jeton),
        Some(demande),
    )
    .await;
    assert_eq!(
        r[0]["resultat"], "recente",
        "jamais deux envois en 24 h : {r}"
    );
}
