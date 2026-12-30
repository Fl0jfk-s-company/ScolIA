//! Socle 27, palier G12 (HTTP) : surface des routes d'effacement et d'accès après la sortie. Les règles métier sont dans
//! `ent-db` (`tests_rgpd_g12.rs`) ; ici : session exigée, droits de chaque geste, forme des réponses, refus neutres.
//!
//! Base locale de labo (cast Harry Potter).

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn appel(
    app: &axum::Router,
    m: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(m).uri(uri);
    if let Some(j) = jeton {
        b = b.header("authorization", format!("Bearer {j}"));
    }
    let req = match corps {
        Some(c) => b
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&c).unwrap()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    (st, v)
}

#[tokio::test]
async fn g12_http_effacement_et_sorties() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip G12 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state.clone());
    let (dir, prof, parent) = (
        cast.direction.token.as_str(),
        cast.prof.token.as_str(),
        cast.parent_lea.token.as_str(),
    );
    let inconnu = Uuid::new_v4();
    let effacement = format!("/rgpd/demandes/{inconnu}/effacement");
    let reglage =
        json!({"compte_eleve_mois": 2, "acces_famille_mois": 6, "prevenir_famille": true});
    let dates = json!({"compte_ferme_le": "2027-07-10", "famille_ferme_le": null, "motif": "essai de droits"});

    let gestes = [
        ("GET", effacement.clone(), None),
        (
            "POST",
            effacement.clone(),
            Some(json!({"codes": ["eleve_photo"]})),
        ),
        ("POST", format!("{effacement}/validation"), None),
        (
            "POST",
            format!("{effacement}/annulation"),
            Some(json!({"motif": "essai de droits"})),
        ),
        ("GET", "/conservation/sorties".to_string(), None),
        (
            "PUT",
            "/conservation/sorties/reglage".to_string(),
            Some(reglage.clone()),
        ),
        (
            "POST",
            format!("/conservation/sorties/{inconnu}/dates"),
            Some(dates),
        ),
    ];
    for (m, uri, corps) in &gestes {
        let (st, _) = appel(&app, m, uri, None, corps.clone()).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "sans session : {m} {uri}");
        for jeton in [prof, parent] {
            let (st, v) = appel(&app, m, uri, Some(jeton), corps.clone()).await;
            assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri} : {v}");
        }
    }

    // La direction : demande ou élève inconnu, refus neutre ; réglage lu, modifié, borné.
    let (st, _) = appel(&app, "GET", &effacement, Some(dir), None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, v) = appel(&app, "GET", "/conservation/sorties", Some(dir), None).await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["reglage"]["compte_eleve_mois"], 3);
    assert_eq!(
        (v["peut_regler"].as_bool(), v["peut_modifier"].as_bool()),
        (Some(true), Some(true))
    );
    let (st, v) = appel(
        &app,
        "PUT",
        "/conservation/sorties/reglage",
        Some(dir),
        Some(reglage),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (_, v) = appel(&app, "GET", "/conservation/sorties", Some(dir), None).await;
    assert_eq!(v["reglage"]["acces_famille_mois"], 6);
    let trop = json!({"compte_eleve_mois": 25, "acces_famille_mois": 6, "prevenir_famille": true});
    let (st, _) = appel(
        &app,
        "PUT",
        "/conservation/sorties/reglage",
        Some(dir),
        Some(trop),
    )
    .await;
    assert!(st.is_client_error());
}
