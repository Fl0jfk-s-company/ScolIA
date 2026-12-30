//! Socle 45, routes HTTP du CDI comme lieu et des pertes (`cdi.rs`, `ent-db/src/cdi_lieu.rs` ; base locale de labo).
//! Sans session : 401. Un parent n'a aucun droit `cdi.*` ni `assiduite.suivre` : 403 partout. Le CPE localise (journée)
//! sans tenir le comptoir (pertes). Les règles d'accueil sont testées dans `ent-db` et `domain-eleve`.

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
async fn cdi_lieu_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip CDI lieu HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let jour = "2026-09-07";
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", format!("/cdi/lieu/journee?jour={jour}"), None),
        ("GET", "/cdi/lieu/creneaux".into(), None),
        (
            "POST",
            "/cdi/lieu/creneaux".into(),
            Some(json!({ "jour_semaine": 1, "debut": "08:00:00", "fin": "17:00:00", "jauge": 10 })),
        ),
        ("POST", format!("/cdi/lieu/creneaux/{id}/retrait"), None),
        (
            "POST",
            "/cdi/lieu/fermetures".into(),
            Some(json!({ "jour": jour, "debut": null, "fin": null, "motif": "réunion" })),
        ),
        (
            "POST",
            "/cdi/lieu/responsables".into(),
            Some(json!({ "jour": jour, "debut": "08:00:00", "fin": "12:00:00" })),
        ),
        (
            "POST",
            "/cdi/lieu/venues".into(),
            Some(
                json!({ "eleve_ids": [cast.eleve_lea_id], "jour": jour, "debut": "09:00:00", "fin": "10:00:00", "deja_la": false }),
            ),
        ),
        (
            "POST",
            format!("/cdi/lieu/venues/{id}/pointage"),
            Some(json!({ "geste": "arrivee", "heure": "09:00:00" })),
        ),
        ("GET", "/cdi/pertes".into(), None),
        (
            "POST",
            "/cdi/pertes".into(),
            Some(json!({ "code_barres": "x", "nature": "perte" })),
        ),
        (
            "POST",
            format!("/cdi/pertes/{id}/issue"),
            Some(json!({ "issue": "remise", "motif": "geste" })),
        ),
        ("GET", "/cdi/manuels".into(), None),
        (
            "POST",
            "/cdi/manuels/titres".into(),
            Some(json!({ "notice_id": id, "niveau": "6e", "offre_id": null })),
        ),
        ("POST", format!("/cdi/manuels/titres/{id}/retrait"), None),
        ("GET", format!("/cdi/manuels/classes/{id}"), None),
        (
            "POST",
            "/cdi/manuels/remises".into(),
            Some(json!({ "eleve_id": cast.eleve_lea_id, "code_barres": "x" })),
        ),
        (
            "POST",
            "/cdi/manuels/retours".into(),
            Some(json!({ "code_barres": "x", "etat": "bon" })),
        ),
        ("POST", format!("/cdi/manuels/remises/{id}/non-rendu"), None),
        (
            "POST",
            format!("/cdi/manuels/remises/{id}/classement"),
            None,
        ),
        ("GET", "/cdi/manuels/suites".into(), None),
        ("GET", "/cdi/recolements".into(), None),
        (
            "POST",
            "/cdi/recolements".into(),
            Some(json!({ "libelle": "essai" })),
        ),
        (
            "POST",
            format!("/cdi/recolements/{id}/scans"),
            Some(json!({ "code_barres": "x" })),
        ),
        ("GET", format!("/cdi/recolements/{id}/bilan"), None),
        (
            "POST",
            format!("/cdi/recolements/{id}/cloture"),
            Some(json!({ "perdus": [] })),
        ),
        ("GET", "/cdi/desherbage?annees=5".into(), None),
        ("GET", "/cdi/inventaire/csv?annee=2026".into(), None),
        ("GET", "/cdi/catalogue/csv".into(), None),
        (
            "POST",
            "/cdi/import".into(),
            Some(json!({ "csv": "titre\nx", "localisation_id": id, "apercu": true })),
        ),
    ];
    for (m, u, c) in &routes {
        assert_eq!(
            appel(&app, m, u, None, c.clone()).await,
            StatusCode::UNAUTHORIZED,
            "{m} {u} sans session"
        );
        assert_eq!(
            appel(&app, m, u, Some(cast.parent_lea.token.as_str()), c.clone()).await,
            StatusCode::FORBIDDEN,
            "{m} {u} parent"
        );
    }
    let cpe = Some(cast.cpe.token.as_str());
    assert_eq!(
        appel(
            &app,
            "GET",
            &format!("/cdi/lieu/journee?jour={jour}"),
            cpe,
            None
        )
        .await,
        StatusCode::OK,
        "le CPE localise les élèves"
    );
    assert_eq!(
        appel(&app, "GET", "/cdi/pertes", cpe, None).await,
        StatusCode::FORBIDDEN,
        "le CPE ne tient pas le comptoir"
    );
}
