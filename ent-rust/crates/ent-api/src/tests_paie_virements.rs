//! Routes HTTP de la RH19d (virement des nets, IBAN, taux nationaux ; base locale de labo).
//! Sans session : 401. Professeur sans droit : 403 (ses routes `/rh/moi/iban` restent les siennes).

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
async fn virements_et_taux_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip RH19d HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let v = format!("/paie/virements-nets/{id}");
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/paie/virements-nets".into(), None),
        (
            "POST",
            "/paie/virements-nets".into(),
            Some(json!({ "calcul_id": id })),
        ),
        ("GET", v.clone(), None),
        (
            "POST",
            format!("{v}/validation"),
            Some(json!({ "mot_de_passe": "x" })),
        ),
        ("POST", format!("{v}/fichier"), Some(json!({}))),
        ("POST", format!("{v}/remise"), Some(json!({}))),
        (
            "POST",
            format!("{v}/annulation"),
            Some(json!({ "motif": "essai de motif" })),
        ),
        ("POST", format!("{v}/ecriture"), Some(json!({}))),
        ("GET", "/rh/iban-a-valider".into(), None),
        (
            "POST",
            format!("/rh/iban-a-valider/{id}/lecture"),
            Some(json!({})),
        ),
        ("GET", "/paie/taux-nationaux".into(), None),
        (
            "POST",
            "/paie/taux-nationaux".into(),
            Some(
                json!({ "code": "smic_horaire", "valeur": 1, "du": "2027-01-01", "source_texte": "essai de source" }),
            ),
        ),
        (
            "POST",
            format!("/paie/taux-nationaux/{id}/validation"),
            Some(json!({})),
        ),
        ("DELETE", format!("/paie/taux-nationaux/{id}"), None),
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
    assert_eq!(
        appel(&app, "GET", "/rh/moi/iban", None, None).await,
        StatusCode::UNAUTHORIZED
    );
    // La fiche d'un autre (ou inexistante) est introuvable, sans même lire le mot de passe.
    assert_eq!(
        appel(
            &app,
            "POST",
            &format!("/rh/moi/iban/{id}"),
            Some(cast.prof.token.as_str()),
            Some(json!({ "iban": "FR76", "mot_de_passe": "x" })),
        )
        .await,
        StatusCode::NOT_FOUND
    );
}
