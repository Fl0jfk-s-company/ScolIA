//! Socle 28, lots MS7 à MS10 (HTTP) : comparaison avec l'outil officiel, support, état du service, aide. Les règles métier sont dans
//! `ent-db` ; ici : session exigée, droits de chaque geste, cloisonnement, forme des réponses. Base locale de labo.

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
async fn doublon_support_etat_et_aide_http() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip MS7-MS10 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let autre = state.ent.seed_labo_cast().await.expect("second cast");
    let app = app(state.clone());
    let (dir, prof, parent) = (
        cast.direction.token.as_str(),
        cast.prof.token.as_str(),
        cast.parent_lea.token.as_str(),
    );
    let inconnu = Uuid::new_v4();
    let jour = state
        .ent
        .jour_etablissement(cast.etablissement_id)
        .await
        .unwrap();
    let depot = json!({"domaine": "effectifs", "periode_debut": jour, "periode_fin": jour, "tableau": "Classe;Effectif\nZZ;3\n"});
    let demande = json!({"categorie": "panne", "gravite": "genant", "objet": "Appel en panne", "texte": "Rien ne s'enregistre."});

    let reserves = [
        ("GET", "/mise-en-service/doublon".to_string(), None),
        (
            "POST",
            "/mise-en-service/doublon".to_string(),
            Some(depot.clone()),
        ),
        ("GET", format!("/mise-en-service/doublon/{inconnu}"), None),
        (
            "PUT",
            format!("/mise-en-service/doublon/ecarts/{inconnu}"),
            Some(json!({"etat": "ouvert"})),
        ),
        ("GET", "/support".to_string(), None),
        ("POST", "/support".to_string(), Some(demande.clone())),
        (
            "PUT",
            format!("/support/{inconnu}"),
            Some(json!({"etat": "close"})),
        ),
        (
            "POST",
            format!("/support/{inconnu}/messages"),
            Some(json!({"texte": "bonjour"})),
        ),
        (
            "PUT",
            format!("/support/autorisations/{inconnu}"),
            Some(json!({"accorder": false})),
        ),
        ("DELETE", format!("/support/autorisations/{inconnu}"), None),
        (
            "PUT",
            "/etat-service/alerte".to_string(),
            Some(json!({"faite": true})),
        ),
    ];
    let ouverts = [
        ("GET", "/etat-service".to_string(), None),
        ("GET", "/aide".to_string(), None),
        (
            "GET",
            "/aide/recherche?q=justifier%20une%20absence".to_string(),
            None,
        ),
        (
            "PUT",
            "/aide/suivi".to_string(),
            Some(json!({"code": "messagerie", "fait": true})),
        ),
    ];
    for (m, uri, corps) in reserves.iter().chain(&ouverts) {
        let (st, _) = appel(&app, m, uri, None, corps.clone()).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "sans session : {m} {uri}");
    }
    for jeton in [prof, parent] {
        for (m, uri, corps) in &reserves {
            let (st, v) = appel(&app, m, uri, Some(jeton), corps.clone()).await;
            assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri} : {v}");
        }
        for (m, uri, corps) in &ouverts {
            let (st, v) = appel(&app, m, uri, Some(jeton), corps.clone()).await;
            assert!(st.is_success(), "{m} {uri} : {st} {v}");
        }
    }
    // Le secrétariat demande de l'aide, il n'ouvre pas les données.
    let sec = cast.administratif.token.as_str();
    let (st, _) = appel(
        &app,
        "PUT",
        &format!("/support/autorisations/{inconnu}"),
        Some(sec),
        Some(json!({"accorder": false})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Comparaison : un tableau illisible est refusé en clair ; un tableau lu donne ses écarts, invisibles d'ailleurs.
    let illisible = json!({"domaine": "effectifs", "periode_debut": jour, "periode_fin": jour, "tableau": "Classe;Effectif\nZZ;abc1\n"});
    let (st, v) = appel(
        &app,
        "POST",
        "/mise-en-service/doublon",
        Some(dir),
        Some(illisible),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
    assert!(v.to_string().contains("Ligne 2"), "{v}");
    let (st, id) = appel(
        &app,
        "POST",
        "/mise-en-service/doublon",
        Some(dir),
        Some(depot),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{id}");
    let ecarts = format!("/mise-en-service/doublon/{}", id.as_str().unwrap());
    let (st, v) = appel(&app, "GET", &ecarts, Some(dir), None).await;
    assert_eq!(st, StatusCode::OK);
    let ecart = v
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["sujet"] == "ZZ")
        .expect("ligne inconnue ici");
    let traiter = format!(
        "/mise-en-service/doublon/ecarts/{}",
        ecart["id"].as_str().unwrap()
    );
    let ailleurs = autre.direction.token.as_str();
    let (_, v) = appel(&app, "GET", &ecarts, Some(ailleurs), None).await;
    assert_eq!(v, json!([]));
    let explique = json!({"etat": "explique", "explication": "classe fermée"});
    let (st, _) = appel(
        &app,
        "PUT",
        &traiter,
        Some(ailleurs),
        Some(explique.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = appel(&app, "PUT", &traiter, Some(dir), Some(explique)).await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Support : ouverte par le secrétariat, suivie, inaccessible d'un autre établissement.
    let (st, n) = appel(&app, "POST", "/support", Some(sec), Some(demande)).await;
    assert_eq!((st, n), (StatusCode::CREATED, json!(1)));
    let (_, v) = appel(&app, "GET", "/support", Some(dir), None).await;
    assert_eq!(v["peut_autoriser"], true);
    let d = v["demandes"][0]["id"].as_str().unwrap().to_string();
    let message = json!({"texte": "Toujours en panne."});
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/support/{d}/messages"),
        Some(ailleurs),
        Some(message.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/support/{d}/messages"),
        Some(sec),
        Some(message),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = appel(
        &app,
        "PUT",
        &format!("/support/{d}"),
        Some(sec),
        Some(json!({"etat": "close"})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // État du service et aide.
    let (st, _) = appel(
        &app,
        "PUT",
        "/etat-service/alerte",
        Some(dir),
        Some(json!({"faite": true})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, v) = appel(&app, "GET", "/etat-service", Some(dir), None).await;
    assert_eq!(
        (v["alerte"].as_bool(), v["avis"].is_object()),
        (Some(true), true)
    );
    let (_, v) = appel(&app, "GET", "/etat-service", Some(parent), None).await;
    assert!(v["avis"].is_null() && v["peut_alerter"] == false);
    let (_, v) = appel(
        &app,
        "GET",
        "/aide/recherche?q=justifier%20une%20absence",
        Some(parent),
        None,
    )
    .await;
    assert_eq!(v[0]["code"], "justifier");
    let (_, v) = appel(&app, "GET", "/aide", Some(parent), None).await;
    assert!(
        v["fiches"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "messagerie" && f["lue"] == true),
        "{v}"
    );
    let (st, _) = appel(
        &app,
        "PUT",
        "/aide/suivi",
        Some(parent),
        Some(json!({"code": "autre", "fait": true})),
    )
    .await;
    assert!(st.is_client_error());
}
