//! Socle 51, lots PBA2 et PBA4 : routes HTTP `/postbac/*` (base locale de labo). Sans session : 401. Les droits
//! `postbac.*` n'ont aucun rôle par défaut (D-017) : professeur et comptabilité reçoivent 403 sur chaque route, lecture
//! comprise. Les règles (modèle par unité, SIRET, un groupe une unité, effectifs par statut) sont testées dans `ent-db`
//! (`tests_postbac_pba2.rs`, `tests_postbac_pba4.rs`).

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
async fn postbac_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip PBA2 HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let annee = format!("annee_id={id}");
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/postbac/references".into(), None),
        ("GET", "/postbac/cfa".into(), None),
        (
            "POST",
            "/postbac/cfa".into(),
            Some(json!({ "raison_sociale": "CFA", "siret": "73282932000074" })),
        ),
        ("GET", "/postbac/unites".into(), None),
        (
            "POST",
            "/postbac/unites".into(),
            Some(
                json!({ "nature": "section_bts", "code": "BTS1", "libelle": "BTS", "du": "2026-09-01" }),
            ),
        ),
        (
            "POST",
            format!("/postbac/unites/{id}/cfa"),
            Some(json!({ "cfa_id": id })),
        ),
        (
            "POST",
            format!("/postbac/unites/{id}/fermer"),
            Some(json!({ "au": "2027-07-01" })),
        ),
        ("GET", format!("/postbac/unites/{id}/sous-publics"), None),
        (
            "POST",
            format!("/postbac/unites/{id}/sous-publics"),
            Some(json!({ "groupe_id": id, "nature": "apprentis" })),
        ),
        ("DELETE", format!("/postbac/sous-publics/{id}"), None),
        (
            "GET",
            format!("/postbac/unites/{id}/periodisation?{annee}"),
            None,
        ),
        (
            "POST",
            format!("/postbac/unites/{id}/periodisation"),
            Some(json!({ "annee_id": id, "mode": "semestres" })),
        ),
        ("GET", format!("/postbac/unites/{id}/effectifs"), None),
        ("GET", format!("/postbac/unites/{id}/etudiants"), None),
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
