//! Socle 49, routes HTTP de la recette parallèle (`paie_rh22.rs` : RH5, RH22 ; base locale de labo).
//! Sans session : 401. Professeur et comptabilité n'ont aucun droit `paie.calculer` ni `paie.valider` par défaut : 403.
//! Les règles de comparaison sont testées dans `ent-db` (`tests_paie_rh22.rs`) et `domain-eleve`.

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
async fn recette_parallele_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip recette parallèle HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        (
            "POST",
            format!("/paie/calculs/{id}/comparaisons"),
            Some(json!({ "source_libelle": "Export éditeur", "bulletins": [] })),
        ),
        ("GET", format!("/paie/calculs/{id}/comparaisons"), None),
        ("GET", format!("/paie/comparaisons/{id}"), None),
        ("POST", format!("/paie/comparaisons/{id}/cloture"), None),
        (
            "POST",
            format!("/paie/ecarts/{id}/explication"),
            Some(json!({ "explication": "arrondi de l'éditeur sur la ligne" })),
        ),
        (
            "POST",
            "/paie/cumuls/reprise".into(),
            Some(json!({ "annee": 2026, "cumuls": [] })),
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
