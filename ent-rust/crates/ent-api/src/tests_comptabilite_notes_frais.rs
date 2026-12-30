//! Socle 48, lot CG6b : routes HTTP `/comptabilite/notes-frais/*` (base locale de labo). Sans session : 401. Aucun droit des notes de
//! frais n'a de rôle par défaut (D-017) : professeur et comptabilité, qui n'ont reçu aucun rôle paramétré, reçoivent 403 sur chaque
//! route, lecture comprise. Les règles sont testées dans `ent-db` (`tests_comptabilite_notes_frais.rs`).

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn etat() -> Option<AppState> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    let mut ent = PgEnt::connect(&url).await.ok()?;
    ent.migrate().await.ok()?;
    ent.install_mail_dry_run();
    Some(AppState::nouveau(ent))
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> StatusCode {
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
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn notes_frais_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip CG6b HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/comptabilite/notes-frais".into(), None),
        (
            "GET",
            "/comptabilite/notes-frais?portee=toutes".into(),
            None,
        ),
        (
            "POST",
            "/comptabilite/notes-frais".into(),
            Some(
                json!({ "objet": "Colloque", "lignes": [{ "date_depense": "2026-12-01", "nature": "repas", "libelle": "x", "montant_ttc_centimes": 100 }] }),
            ),
        ),
        ("GET", "/comptabilite/notes-frais/parametres".into(), None),
        (
            "PUT",
            "/comptabilite/notes-frais/parametres".into(),
            Some(json!({ "plafond_note_centimes": 1000 })),
        ),
        (
            "GET",
            "/comptabilite/notes-frais/bareme?annee=2026".into(),
            None,
        ),
        (
            "GET",
            "/comptabilite/notes-frais/bareme/estimer?distance_km=10&cv_fiscaux=5".into(),
            None,
        ),
        (
            "PUT",
            format!("/comptabilite/notes-frais/bareme/{id}"),
            Some(json!({ "tranche1_milli": 600 })),
        ),
        ("GET", "/comptabilite/notes-frais/totaux".into(), None),
        ("GET", format!("/comptabilite/notes-frais/{id}"), None),
        (
            "PUT",
            format!("/comptabilite/notes-frais/{id}"),
            Some(json!({ "objet": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/soumettre"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/valider"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/refuser"),
            Some(json!({ "motif": "non" })),
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/renvoyer"),
            Some(json!({ "motif": "à compléter" })),
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/annuler"),
            Some(json!({ "motif": "doublon" })),
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/comptabiliser"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/notes-frais/{id}/regler"),
            Some(json!({ "moyen": "virement" })),
        ),
    ];
    for (m, u, c) in &routes {
        assert_eq!(
            appel(&app, m, u, None, c.clone()).await,
            StatusCode::UNAUTHORIZED,
            "{m} {u} sans session"
        );
        for (nom, jeton) in [
            ("prof", cast.prof.token.as_str()),
            ("compta", cast.compta.token.as_str()),
        ] {
            assert_eq!(
                appel(&app, m, u, Some(jeton), c.clone()).await,
                StatusCode::FORBIDDEN,
                "{m} {u} {nom} sans rôle paramétré"
            );
        }
    }
}
