//! Socle 49, routes HTTP du profil de cotisation, du pré-contrôle et du solde de tout compte (base locale de labo).
//! Sans session : 401. Professeur sans droit : 403. Les règles sont testées dans `ent-db` (`tests_paie_dossier.rs`,
//! `tests_paie_depart.rs`).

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
async fn profil_precontrole_et_solde_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip paie dossier HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", format!("/rh/contrats/{id}/profil"), None),
        (
            "PUT",
            format!("/rh/contrats/{id}/profil"),
            Some(json!({ "du": "2026-09-01", "population": "non_cadre" })),
        ),
        (
            "GET",
            format!("/paie/precontrole?employeur={id}&annee=2026&mois=10"),
            None,
        ),
        (
            "POST",
            format!("/paie/contrats/{id}/solde"),
            Some(json!({
                "cp_jours_precedents_milli": 0,
                "cp_jours_en_cours_milli": 0,
                "cp_jours_acquis_en_cours_milli": 0
            })),
        ),
        ("GET", format!("/paie/salaries/{id}/soldes"), None),
        ("POST", format!("/paie/soldes/{id}/annuler"), None),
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
