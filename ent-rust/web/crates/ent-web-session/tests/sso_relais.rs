//! Relais de la connexion par un compte externe (socle 9, X8), devant un faux ent-api : ce qui passe et ce qui ne passe pas.
//! Sans base ni réseau.

use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceExt;

const ORIGINE: &str = "http://localhost:3000";
const LIEN: &str = "__Host-ent_oidc=secret-du-navigateur";
const SESSION: &str = "__Host-ent_session=jeton-de-session";

/// Rend ce que le relais a transmis.
async fn vu(h: HeaderMap, Json(corps): Json<Value>) -> Json<Value> {
    let lire = |n| h.get(n).and_then(|v| v.to_str().ok()).map(str::to_string);
    Json(json!({
        "cookie": lire(header::COOKIE),
        "authorization": lire(header::AUTHORIZATION),
        "corps": corps,
        "url": "https://idp.test/autoriser",
    }))
}

async fn connexion(h: HeaderMap) -> Json<Value> {
    assert_eq!(
        h[header::COOKIE],
        LIEN,
        "seul le cookie de liaison est transmis"
    );
    let fin = chrono::Utc::now() + chrono::Duration::hours(1);
    Json(json!({ "token": "nouveau-jeton", "expires_at": fin.to_rfc3339() }))
}

fn site() -> Router {
    let api = Router::new()
        .route("/auth/oidc/idp/start", post(vu))
        .route("/auth/oidc/idp/lier", post(vu))
        .route("/auth/oidc/lier/terminer", post(vu))
        .route("/auth/oidc/complete", post(connexion));
    ent_web_session::passerelle(
        api,
        ent_web_session::Config {
            origines: vec![ORIGINE.into()],
            secure: true,
            duree_max: Duration::from_secs(43_200),
            inactivite: Duration::from_secs(7_200),
        },
    )
}

async fn appeler(
    uri: &str,
    cookies: Option<&str>,
    csrf: bool,
    corps: Value,
) -> (StatusCode, HeaderMap, Value) {
    let mut req = Request::post(uri)
        .header(header::ORIGIN, ORIGINE)
        .header(header::CONTENT_TYPE, "application/json");
    if csrf {
        req = req.header("X-ENT-CSRF", "1");
    }
    if let Some(c) = cookies {
        req = req.header(header::COOKIE, c);
    }
    let rep = site()
        .oneshot(req.body(Body::from(corps.to_string())).unwrap())
        .await
        .unwrap();
    let (statut, entetes) = (rep.status(), rep.headers().clone());
    let octets = to_bytes(rep.into_body(), 65_536).await.unwrap();
    (
        statut,
        entetes,
        serde_json::from_slice(&octets).unwrap_or_default(),
    )
}

#[tokio::test]
async fn la_connexion_pose_un_cookie_et_ne_rend_pas_le_jeton() {
    let tous = format!("{SESSION}; {LIEN}; autre=1");
    let retour = json!({ "code": "c", "state": "s" });
    let (st, h, v) = appeler("/web/session/sso/fin", Some(&tous), true, retour).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v.get("token").is_none(), "jeton jamais lisible par la page");
    let pose = h[header::SET_COOKIE].to_str().unwrap();
    assert!(pose.starts_with("__Host-ent_session=nouveau-jeton"));
    assert!(pose.contains("HttpOnly") && pose.contains("Secure"));
}

#[tokio::test]
async fn lier_transmet_la_session_et_le_mot_de_passe_sans_les_cookies() {
    let corps = json!({ "slug": "idp", "current_password": "secret" });
    let tous = format!("{SESSION}; {LIEN}");
    let (st, _, v) = appeler("/web/session/sso/lier", Some(&tous), true, corps.clone()).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["authorization"], "Bearer jeton-de-session");
    assert_eq!(v["corps"]["current_password"], "secret");
    assert!(v["cookie"].is_null(), "aucun cookie à l'aller");

    let retour = json!({ "code": "c", "state": "lier.s" });
    let (_, _, v) = appeler("/web/session/sso/lier-fin", Some(&tous), true, retour).await;
    assert_eq!(v["cookie"], LIEN);
    assert_eq!(v["authorization"], "Bearer jeton-de-session");

    let (st, _, _) = appeler("/web/session/sso/lier", Some(LIEN), true, corps).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED, "sans session, rien ne se lie");
}

#[tokio::test]
async fn sans_en_tete_ou_avec_un_fournisseur_mal_forme_rien_ne_part() {
    for uri in ["debut", "fin", "lier", "lier-fin"] {
        let uri = format!("/web/session/sso/{uri}");
        let (st, _, _) = appeler(&uri, Some(SESSION), false, json!({ "slug": "idp" })).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri} sans en-tête anti-CSRF");
    }
    for slug in ["", "../complete", "idp/start?x="] {
        let (st, _, _) = appeler(
            "/web/session/sso/debut",
            None,
            true,
            json!({ "slug": slug }),
        )
        .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{slug}");
    }
    let (st, _, _) = appeler(
        "/web/api/auth/oidc/complete",
        Some(LIEN),
        true,
        json!({ "code": "c", "state": "s" }),
    )
    .await;
    assert!(!st.is_success(), "jamais par le relais ordinaire : {st}");
}
