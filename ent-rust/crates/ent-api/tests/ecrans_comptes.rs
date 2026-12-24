//! Pages légales publiques et invitation groupée des comptes en attente (HTTP, base locale, messagerie à blanc).
//!
//! Sans `ENT_DATABASE_URL` : tests ignorés proprement.

#![cfg(feature = "labo")]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const MDP: &str = "DevLocalPass1!";

async fn banc() -> Option<(axum::Router, sqlx::PgPool)> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    ent_db::assert_local_postgres_url(&url).expect("base de test locale uniquement");
    let mut ent = ent_db::PgEnt::connect(&url).await.expect("base");
    ent.migrate().await.expect("migrations");
    ent.install_mail_dry_run();
    let base = sqlx::PgPool::connect(&url).await.expect("base de test");
    Some((ent_api::app(ent_api::AppState::nouveau(ent)), base))
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(methode).uri(uri);
    if let Some(t) = jeton {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = match corps {
        Some(c) => b
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&c).unwrap()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let statut = res.status();
    let octets = res.into_body().collect().await.unwrap().to_bytes();
    (statut, serde_json::from_slice(&octets).unwrap_or(json!({})))
}

/// Compte de labo : (jeton, identifiant).
async fn inscrire(app: &axum::Router, etab: Uuid, role: &str) -> (String, Uuid) {
    let email = format!("ecrans-{role}-{}@ent.local", Uuid::new_v4().simple());
    let corps = json!({"email": email, "password": MDP, "etablissement_id": etab, "role": role});
    let (st, _) = appel(app, "POST", "/auth/register", None, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "register {role}");
    let corps = json!({"email": email, "password": MDP, "etablissement_id": etab});
    let (st, b) = appel(app, "POST", "/auth/login", None, Some(corps)).await;
    assert_eq!(st, StatusCode::OK, "login");
    (
        b["token"].as_str().unwrap().to_string(),
        Uuid::parse_str(b["user_id"].as_str().unwrap()).unwrap(),
    )
}

#[tokio::test]
async fn les_mentions_sont_publiques_mais_seule_la_direction_les_regle() {
    let Some((app, _)) = banc().await else { return };
    let etab = Uuid::new_v4();
    let (admin, _) = inscrire(&app, etab, "admin").await;
    let (parent, _) = inscrire(&app, etab, "parent").await;
    let (_, base) = banc().await.expect("base");
    let journal = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'mentions_publiques_modifiees'",
        )
        .bind(etab)
        .fetch_one(&base)
        .await
        .unwrap()
    };
    let public = format!("/public/mentions?etablissement_id={etab}");
    let reglage = "/etablissement/mentions";

    let (st, _) = appel(&app, "GET", &public, None, None).await;
    assert_eq!(st, StatusCode::OK);
    // Ouvrir le réglage ne modifie rien : rien au journal.
    let (st, _) = appel(&app, "GET", reglage, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(journal().await, 0);
    let saisie = json!({"editeur_nom": "Association Test", "siret": "12345678901234", "version_attendue": 0});
    let (st, _) = appel(&app, "PUT", reglage, Some(&parent), Some(saisie.clone())).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, r) = appel(&app, "PUT", reglage, Some(&admin), Some(saisie.clone())).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert!(
        !r["manquants"].as_array().unwrap().is_empty(),
        "l'hébergeur manque encore : {r}"
    );
    // Version périmée : rien n'est écrasé.
    let (st, _) = appel(&app, "PUT", reglage, Some(&admin), Some(saisie)).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (_, p) = appel(&app, "GET", &public, None, None).await;
    assert!(p.to_string().contains("Association Test"), "{p}");
    let (st, _) = appel(&app, "GET", reglage, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(journal().await, 1, "un seul enregistrement réussi");
}

#[tokio::test]
async fn les_invitations_groupees_respectent_les_droits_et_le_delai() {
    let Some((app, base)) = banc().await else {
        return;
    };
    let etab = Uuid::new_v4();
    let (admin, _) = inscrire(&app, etab, "admin").await;
    let (prof, _) = inscrire(&app, etab, "prof").await;
    let (_, parent) = inscrire(&app, etab, "parent").await;
    // Compte jamais activé : marqué comme tel et sans session.
    sqlx::query("UPDATE ent_user SET activation_attendue = true WHERE id = $1")
        .bind(parent)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_session WHERE user_id = $1")
        .bind(parent)
        .execute(&base)
        .await
        .unwrap();

    // Accès suspendu, jamais activé : aucun lien ne doit lui parvenir.
    let (_, suspendu) = inscrire(&app, etab, "parent").await;
    sqlx::query("UPDATE ent_user SET activation_attendue = true WHERE id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_session WHERE user_id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_membership SET etat = 'suspendu' WHERE user_id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    // Élève sans compte : il passe par la lecture de son adresse.
    let corps = json!({"nom": "Sanscompte", "prenom": "Ela", "classe": "3A"});
    let (st, eleve) = appel(&app, "POST", "/eleves", Some(&admin), Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{eleve}");

    let attente = "/comptes/invitations/attente";
    let (st, _) = appel(&app, "GET", attente, Some(&prof), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, a) = appel(&app, "GET", attente, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK, "{a}");
    let ligne = a["lignes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == Value::String(parent.to_string()))
        .unwrap_or_else(|| panic!("le parent jamais activé doit être listé : {a}"));
    assert_eq!(ligne["etat"], "a_envoyer");
    let listes = a.to_string();
    assert!(
        !listes.contains(&suspendu.to_string()),
        "accès suspendu listé : {a}"
    );
    assert!(
        listes.contains("Sanscompte"),
        "élève sans compte absent : {a}"
    );

    let envoyer = "/comptes/invitations/envoyer";
    let demande = json!({"comptes": [parent], "eleves": []});
    let (st, r) = appel(&app, "POST", envoyer, Some(&admin), Some(demande.clone())).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r[0]["resultat"], "envoyee", "{r}");
    let (_, r) = appel(&app, "POST", envoyer, Some(&admin), Some(demande)).await;
    assert_eq!(
        r[0]["resultat"], "recente",
        "jamais deux envois en 24 h : {r}"
    );
}
