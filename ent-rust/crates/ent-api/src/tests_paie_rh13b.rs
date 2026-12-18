//! Socle 49, routes HTTP de la RH13b (`paie_rh13b.rs` : indemnité de congés, provision ; base locale de labo).
//! Sans session : 401. Professeur sans droit `paie.calculer` : 403.
//! Les règles de calcul sont testées dans `ent-paie` (`conges.rs`).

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
async fn conges_provision_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip RH13b HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", format!("/rh/salaries/{id}/indemnite-conges"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/indemnite-conges"),
            Some(json!({ "annee_reference": 2025, "jours_pris_milli": 5000 })),
        ),
        (
            "GET",
            format!("/paie/employeurs/{id}/provision-conges"),
            None,
        ),
        (
            "POST",
            format!("/paie/employeurs/{id}/provision-conges"),
            Some(json!({ "au": "2026-05-31", "taux_charges_pm": 450000 })),
        ),
    ];
    for (m, u, c) in &routes {
        assert_eq!(
            appel(&app, m, u, None, c.clone()).await,
            StatusCode::UNAUTHORIZED,
            "{m} {u} sans session"
        );
        assert_eq!(
            appel(&app, m, u, Some(cast.prof.token.as_str()), c.clone()).await,
            StatusCode::FORBIDDEN,
            "{m} {u} prof"
        );
    }
}
