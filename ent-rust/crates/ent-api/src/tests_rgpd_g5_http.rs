//! Socle 27, palier G5 (HTTP) : les routes `/rgpd/violations/*` du registre des violations répondent comme le contrat
//! le dit. Les règles métier sont dans `ent-db` (`tests_rgpd_g5.rs`) ; ici on vérifie **la surface** : session exigée,
//! déclaration ouverte à tout personnel et fermée aux familles, minimisation de ce que voit le déclarant, droits de
//! gestion et de décision, export CSV, refus neutres.
//!
//! Base locale de labo (cast Harry Potter).

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ent_auth::{Action, Portee};
use ent_db::{Droit, RoleSaisie};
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

/// Le parcours de bout en bout par HTTP : un professeur déclare, la direction instruit et clôt, et les refus attendus.
#[tokio::test]
async fn g5_http_registre_parcours_et_refus() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip G5 HTTP: ENT_DATABASE_URL");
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

    // Sans session : 401 (la route existe).
    for (m, uri) in [
        ("GET", "/rgpd/violations"),
        ("POST", "/rgpd/violations"),
        ("GET", "/rgpd/violations/declarations"),
        ("POST", "/rgpd/violations/declarations"),
        ("GET", "/rgpd/violations/export.csv"),
    ] {
        let (st, _) = appel(&app, m, uri, None, Some(json!({}))).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "{m} {uri}");
    }

    // Une famille ne déclare pas (elle passe par le guichet des droits) ; un professeur déclare.
    let (st, _) = appel(
        &app,
        "POST",
        "/rgpd/violations/declarations",
        Some(parent),
        Some(json!({"intitule": "x"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, v) = appel(
        &app,
        "POST",
        "/rgpd/violations/declarations",
        Some(prof),
        Some(json!({"intitule": "Clé USB avec les notes de 4e B perdue dans le bus"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let id: Uuid = v["id"].as_str().unwrap().parse().unwrap();
    assert!(v["reference"].as_str().unwrap().starts_with("V-"));
    assert_eq!(v["avancement"], "recue");
    // Minimisation : le déclarant ne reçoit ni le risque, ni l'échéance, ni la chronologie.
    for champ in ["risque", "echeance_cnil_le", "chronologie", "categories"] {
        assert!(v.get(champ).is_none(), "{champ} exposé au déclarant");
    }
    let (st, v) = appel(
        &app,
        "GET",
        "/rgpd/violations/declarations",
        Some(prof),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(v
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == id.to_string()));

    // Le registre et la fiche sont fermés au professeur.
    for uri in [
        "/rgpd/violations".to_string(),
        format!("/rgpd/violations/{id}"),
        "/rgpd/violations/export.csv".into(),
    ] {
        let (st, _) = appel(&app, "GET", &uri, Some(prof), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri}");
    }

    // La direction voit la fiche, avec l'horloge des 72 h.
    let (st, v) = appel(
        &app,
        "GET",
        &format!("/rgpd/violations/{id}"),
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["etat"], "ouverte");
    assert!(v["heures_restantes"].as_i64().unwrap() >= 71);
    // Violation inconnue : 404 neutre.
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/rgpd/violations/{}", Uuid::new_v4()),
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Qualification, avis du DPO, décision, non-notification, clôture.
    let (st, v) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/qualification"),
        Some(dir),
        Some(json!({
            "nature_incident": "violation", "confidentialite": true, "categories": ["eva.note"],
            "personnes_nombre": 28, "personnes_estime": false, "personnes_mineurs": true,
            "consequences": "clé retrouvée scellée le soir même"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert!(v["risque_propose"].is_string());
    // Valeur hors liste : 400.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/risque"),
        Some(dir),
        Some(json!({"risque": "moyen", "motif": "x"})),
    )
    .await;
    assert!(
        st == StatusCode::BAD_REQUEST
            || st == StatusCode::CONFLICT
            || st == StatusCode::UNPROCESSABLE_ENTITY,
        "{st}"
    );
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/avis-dpo"),
        Some(dir),
        Some(json!({"texte": "DPO : clé retrouvée intacte, risque faible"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, v) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/risque"),
        Some(dir),
        Some(json!({"risque": "faible", "motif": "support retrouvé scellé, aucune lecture possible"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/non-notification"),
        Some(dir),
        Some(json!({"texte": "risque faible décidé après avis du DPO"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, v) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/cloture"),
        Some(dir),
        Some(json!({"texte": "clés USB chiffrées pour tous les personnels"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["etat"], "close");
    // Une violation close ne se modifie plus : 409.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/mesures"),
        Some(dir),
        Some(json!({"nature": "prise", "texte": "après coup"})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Le déclarant voit l'avancement, rien d'autre.
    let (_, v) = appel(
        &app,
        "GET",
        "/rgpd/violations/declarations",
        Some(prof),
        None,
    )
    .await;
    let d = v
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id.to_string())
        .unwrap()
        .clone();
    assert_eq!(d["avancement"], "close");

    // Registre filtré et export CSV.
    let (st, v) = appel(&app, "GET", "/rgpd/violations?etat=close", Some(dir), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v.as_array().unwrap().iter().all(|l| l["etat"] == "close"));
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/rgpd/violations/export.csv")
                .header("authorization", format!("Bearer {dir}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ct = res
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(ct.starts_with("text/csv"), "{ct}");
    let corps =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(corps.contains("Clé USB avec les notes"));
}

/// Contre-revue G5, E1 et M6 : un rôle « DPO » qui ne porte que `violations.gerer` lit la fiche et qualifie, mais les
/// routes ★ lui répondent 403 : décision du risque, non-notification, information, exception à l'information, et
/// classement en « incident de sécurité » (requalification ou saisie directe).
#[tokio::test]
async fn g5_http_gerer_seul_refuse_aux_routes_etoile() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip G5 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state.clone());
    let etab = cast.etablissement_id;
    let role = state
        .ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            RoleSaisie {
                nom: format!("DPO {}", Uuid::new_v4()),
                description: Some("délégué à la protection des données".into()),
                modele: None,
                droits: vec![Droit {
                    action: Action::ViolationsGerer,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                }],
            },
        )
        .await
        .expect("rôle DPO");
    state
        .ent
        .attribuer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            role.id,
            cast.administratif.user_id,
            None,
        )
        .await
        .expect("attribution");
    let (dir, dpo) = (
        cast.direction.token.as_str(),
        cast.administratif.token.as_str(),
    );
    let (st, v) = appel(
        &app,
        "POST",
        "/rgpd/violations",
        Some(dir),
        Some(json!({"intitule": "Liste de classe envoyée à tout le niveau"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let id: Uuid = v["id"].as_str().unwrap().parse().unwrap();

    // Le DPO lit la fiche et qualifie.
    let (st, v) = appel(
        &app,
        "GET",
        &format!("/rgpd/violations/{id}"),
        Some(dpo),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    let (st, v) = appel(
        &app,
        "POST",
        &format!("/rgpd/violations/{id}/qualification"),
        Some(dpo),
        Some(json!({
            "nature_incident": "violation", "confidentialite": true, "categories": ["scol.registre"],
            "personnes_nombre": 28, "personnes_estime": false, "personnes_mineurs": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");

    // Routes ★ : 403.
    for (chemin, corps) in [
        (
            "risque",
            json!({"risque": "faible", "motif": "nom et classe seulement"}),
        ),
        (
            "non-notification",
            json!({"texte": "risque faible décidé après avis du DPO"}),
        ),
        (
            "information",
            json!({"message": "Des noms et classes ont été visibles par d'autres familles.", "confirmation": 1}),
        ),
        (
            "non-information",
            json!({"texte": "fichier chiffré, clé intacte"}),
        ),
        (
            "qualification",
            json!({"nature_incident": "incident_securite"}),
        ),
    ] {
        let (st, v) = appel(
            &app,
            "POST",
            &format!("/rgpd/violations/{id}/{chemin}"),
            Some(dpo),
            Some(corps),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{chemin} : {v}");
    }
    let (st, v) = appel(
        &app,
        "POST",
        "/rgpd/violations",
        Some(dpo),
        Some(json!({"intitule": "Tentative d'hameçonnage reçue", "incident_securite": true})),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::FORBIDDEN,
        "saisie directe d'un incident : {v}"
    );

    // Rien n'a bougé : toujours une violation, sans risque décidé.
    let (st, v) = appel(
        &app,
        "GET",
        &format!("/rgpd/violations/{id}"),
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["nature_incident"], "violation");
    assert!(v["risque"].is_null(), "{v}");
}

/// Complément G5 (NX27-18) : fiche et registre en PDF, réservés aux gestionnaires, jamais en cache, 404 neutre.
#[tokio::test]
async fn g5_http_fiches_pdf() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip G5 HTTP PDF: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state.clone());
    let (dir, prof) = (cast.direction.token.as_str(), cast.prof.token.as_str());
    let (st, v) = appel(
        &app,
        "POST",
        "/rgpd/violations/declarations",
        Some(prof),
        Some(json!({"intitule": "Liste de la 3e A affichée par erreur sur le portail"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{v}");
    let id: Uuid = v["id"].as_str().unwrap().parse().unwrap();
    let reference = v["reference"].as_str().unwrap().to_string();

    let fiche = format!("/rgpd/violations/{id}/fiche.pdf");
    // Sans session : 401 ; le déclarant (professeur) n'a pas le registre : 403.
    for uri in [fiche.as_str(), "/rgpd/violations/registre.pdf"] {
        let (st, _) = appel(&app, "GET", uri, None, None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "{uri}");
        let (st, _) = appel(&app, "GET", uri, Some(prof), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri}");
    }
    // Violation inconnue : 404 neutre.
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/rgpd/violations/{}/fiche.pdf", Uuid::new_v4()),
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Filtre invalide : refusé comme pour le registre à l'écran.
    let (st, _) = appel(
        &app,
        "GET",
        "/rgpd/violations/registre.pdf?etat=perdue",
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    for (uri, nom) in [
        (fiche.clone(), format!("violation-{reference}.pdf")),
        (
            "/rgpd/violations/registre.pdf?a_notifier=true".to_string(),
            "registre-violations.pdf".to_string(),
        ),
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header("authorization", format!("Bearer {dir}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        let h = |n: &str| res.headers().get(n).unwrap().to_str().unwrap().to_string();
        assert_eq!(h("content-type"), "application/pdf");
        assert_eq!(h("cache-control"), "no-store");
        assert_eq!(
            h("content-disposition"),
            format!("attachment; filename=\"{nom}\"")
        );
        let corps = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        assert!(corps.starts_with(b"%PDF-"), "{uri}");
        let texte = ent_pdf::releve::texte(&corps);
        assert!(texte.contains(&reference), "{uri} : {texte}");
    }
}
