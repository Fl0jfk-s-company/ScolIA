//! Socle 48, lot CG3b : routes HTTP `/comptabilite/recurrences/*` et `/comptabilite/achats/relances/*` (base locale de labo). Sans session : 401. Aucun droit d'achats n'a de rôle par défaut (D-017) : professeur et comptabilité, qui n'ont reçu aucun rôle paramétré, reçoivent 403 sur chaque
//! route, lecture comprise. Les règles sont testées dans `ent-db` (`tests_comptabilite_recurrences.rs`).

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
async fn recurrences_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip CG3b HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let corps = json!({ "objet": "Lait", "periodicite": "hebdomadaire", "jour_semaine": 1, "date_debut": "2026-12-21",
        "lignes": [{ "designation": "Lait", "quantite": 10, "pu_ht_centimes": 100, "tva_bp": 550, "compte_numero": "606100" }] });
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/comptabilite/recurrences".into(), None),
        (
            "GET",
            "/comptabilite/recurrences?portee=toutes".into(),
            None,
        ),
        (
            "POST",
            "/comptabilite/recurrences".into(),
            Some(corps.clone()),
        ),
        ("GET", format!("/comptabilite/recurrences/{id}"), None),
        (
            "PUT",
            format!("/comptabilite/recurrences/{id}"),
            Some(corps),
        ),
        (
            "POST",
            format!("/comptabilite/recurrences/{id}/generer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/recurrences/{id}/suspendre"),
            Some(json!({ "motif": "vacances" })),
        ),
        (
            "POST",
            format!("/comptabilite/recurrences/{id}/reprendre"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/recurrences/{id}/terminer"),
            Some(json!({ "motif": "fin" })),
        ),
        (
            "GET",
            "/comptabilite/achats/relances/parametres".into(),
            None,
        ),
        (
            "PUT",
            "/comptabilite/achats/relances/parametres".into(),
            Some(json!({ "relance_max": 3 })),
        ),
        (
            "GET",
            "/comptabilite/achats/relances/en-attente".into(),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/relances/{id}/relancer"),
            None,
        ),
        ("GET", "/comptabilite/achats/regroupables".into(), None),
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
