//! Socle 49, routes HTTP de la RH13a (`paie_rh13a.rs` : règles des absences, IJSS, maintien ; base locale de labo).
//! Sans session : 401. Professeur sans droit `paie.calculer` : 403.
//! Les règles de comparaison sont testées dans `ent-db` (`tests_paie_rh12c.rs`, `tests_paie_rh13a.rs`).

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
async fn absences_ijss_maintien_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip RH13a HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/paie/regles-absences".into(), None),
        (
            "PUT",
            "/paie/regles-absences/maladie".into(),
            Some(json!({ "methode_retenue": "jours_ouvres", "maintien": "aucun" })),
        ),
        ("GET", format!("/rh/salaries/{id}/arrets"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/arrets"),
            Some(json!({ "du": "2026-12-01", "au": "2026-12-04", "professionnel": false })),
        ),
        ("POST", format!("/rh/arrets/{id}/annuler"), Some(json!({}))),
        ("GET", format!("/rh/salaries/{id}/ijss"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/ijss"),
            Some(
                json!({ "du": "2026-12-01", "au": "2026-12-04", "montant_centimes": 1000, "subrogation": true }),
            ),
        ),
        (
            "POST",
            format!("/rh/ijss/{id}/percue"),
            Some(json!({ "le": "2026-12-05" })),
        ),
        (
            "POST",
            "/paie/maintien/simulation".into(),
            Some(
                json!({ "salarie_id": id, "annee": 2026, "mois": 12, "avec_carence": true, "jours_deja": 0, "jours_mois": 10 }),
            ),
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
