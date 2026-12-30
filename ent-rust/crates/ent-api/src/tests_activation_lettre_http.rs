//! Socle 28, lots MS6 et MS7 (HTTP) : lettres d'activation, séances en classe, notes du professeur, dossier imprimable. Les règles sont
//! dans `ent-db` ; ici : routes publiques et réservées, cloisonnement, réponses jamais mises en cache. Base locale de labo.

use super::*;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

struct Recu {
    statut: StatusCode,
    type_contenu: String,
    cache: String,
    corps: Vec<u8>,
}

impl Recu {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.corps).unwrap_or(Value::Null)
    }
}

async fn appel(
    app: &axum::Router,
    m: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> Recu {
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
    let entete = |h: header::HeaderName| {
        res.headers()
            .get(h)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let (statut, type_contenu, cache) = (
        res.status(),
        entete(header::CONTENT_TYPE),
        entete(header::CACHE_CONTROL),
    );
    let corps = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    Recu {
        statut,
        type_contenu,
        cache,
        corps,
    }
}

#[tokio::test]
async fn lettres_seances_notes_et_dossier_http() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip MS6 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let autre = state.ent.seed_labo_cast().await.expect("second cast");
    let app = app(state.clone());
    let (dir, parent) = (
        cast.direction.token.as_str(),
        cast.parent_lea.token.as_str(),
    );
    let inconnu = Uuid::new_v4();
    let notes =
        json!({"cours_id": inconnu, "periode_id": inconnu, "tableau": "Élève;Moyenne\nX Y;12\n"});

    // Tout ce qui n'est pas la saisie d'une lettre exige une session, puis un droit.
    let reserves = [
        ("GET", "/mise-en-service/lettres".to_string(), None),
        (
            "POST",
            "/mise-en-service/lettres".to_string(),
            Some(json!({"public": "personnels"})),
        ),
        ("GET", "/mise-en-service/seances".to_string(), None),
        (
            "POST",
            "/mise-en-service/seances".to_string(),
            Some(json!({"classe_id": inconnu})),
        ),
        (
            "DELETE",
            format!("/mise-en-service/seances/{inconnu}"),
            None,
        ),
        ("GET", "/mise-en-service/dossier/pdf".to_string(), None),
        (
            "POST",
            "/mise-en-service/doublon/mes-notes".to_string(),
            Some(notes.clone()),
        ),
    ];
    for (m, uri, corps) in &reserves {
        assert_eq!(
            appel(&app, m, uri, None, corps.clone()).await.statut,
            StatusCode::UNAUTHORIZED,
            "sans session : {m} {uri}"
        );
        let r = appel(&app, m, uri, Some(parent), corps.clone()).await;
        assert!(
            [StatusCode::FORBIDDEN, StatusCode::NOT_FOUND].contains(&r.statut),
            "famille : {m} {uri} : {}",
            r.statut
        );
    }

    // Lettre inconnue : refus en clair, sans session, dans chaque étape ; un établissement est exigé.
    for (uri, corps) in [
        (
            "/activation/lettre",
            json!({"code": "ABCD-EFGH-2345", "etablissement_id": cast.etablissement_id}),
        ),
        (
            "/activation/lettre",
            json!({"code": "ABCD-EFGH-2345", "seance": "123456", "etablissement_id": cast.etablissement_id}),
        ),
        (
            "/activation/lettre",
            json!({"code": "court", "etablissement_id": cast.etablissement_id}),
        ),
        (
            "/activation/lettre/confirmer",
            json!({"code": "ABCD-EFGH-2345", "confirmation": "123456", "etablissement_id": cast.etablissement_id}),
        ),
        ("/activation/lettre", json!({"code": "ABCD-EFGH-2345"})),
    ] {
        let r = appel(&app, "POST", uri, None, Some(corps)).await;
        assert!(
            r.statut.is_client_error() && r.statut != StatusCode::UNAUTHORIZED,
            "{uri} : {}",
            r.statut
        );
    }

    // Séance : le code n'est rendu qu'à l'ouverture, jamais gardé par le navigateur, inaccessible d'un autre établissement.
    let l = appel(&app, "GET", "/mise-en-service/seances", Some(dir), None).await;
    let classe = l.json()[0]["classe_id"].clone();
    let ailleurs = autre.direction.token.as_str();
    let ouvrir = json!({"classe_id": classe});
    assert_eq!(
        appel(
            &app,
            "POST",
            "/mise-en-service/seances",
            Some(ailleurs),
            Some(ouvrir.clone())
        )
        .await
        .statut,
        StatusCode::NOT_FOUND
    );
    let s = appel(
        &app,
        "POST",
        "/mise-en-service/seances",
        Some(dir),
        Some(ouvrir),
    )
    .await;
    assert_eq!((s.statut, s.cache.as_str()), (StatusCode::OK, "no-store"));
    assert_eq!(s.json()["code"].as_str().map(str::len), Some(6));
    let l = appel(&app, "GET", "/mise-en-service/seances", Some(dir), None).await;
    assert!(!String::from_utf8_lossy(&l.corps).contains("\"code\""));
    let fermer = format!(
        "/mise-en-service/seances/{}",
        s.json()["id"].as_str().unwrap()
    );
    assert_eq!(
        appel(&app, "DELETE", &fermer, Some(ailleurs), None)
            .await
            .statut,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        appel(&app, "DELETE", &fermer, Some(dir), None).await.statut,
        StatusCode::NO_CONTENT
    );

    // Lettres et dossier : des PDF qui ne restent nulle part.
    let v = appel(&app, "GET", "/mise-en-service/lettres", Some(dir), None).await;
    assert_eq!(v.statut, StatusCode::OK);
    assert!(v.json()["classes"].is_array());
    let d = appel(&app, "GET", "/mise-en-service/dossier/pdf", Some(dir), None).await;
    assert_eq!(
        (d.statut, d.type_contenu.as_str(), d.cache.as_str()),
        (StatusCode::OK, "application/pdf", "no-store")
    );
    assert!(d.corps.starts_with(b"%PDF"));

    // Notes : le tableau est lu avant tout ; le cours d'un autre est refusé.
    let prof = cast.prof.token.as_str();
    let illisible = json!({"cours_id": inconnu, "periode_id": inconnu, "tableau": "rien"});
    let r = appel(
        &app,
        "POST",
        "/mise-en-service/doublon/mes-notes",
        Some(prof),
        Some(illisible),
    )
    .await;
    assert_eq!(r.statut, StatusCode::UNPROCESSABLE_ENTITY);
    let r = appel(
        &app,
        "POST",
        "/mise-en-service/doublon/mes-notes",
        Some(prof),
        Some(notes),
    )
    .await;
    assert_eq!(r.statut, StatusCode::NOT_FOUND);
}
