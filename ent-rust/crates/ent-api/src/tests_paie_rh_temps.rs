//! Socle 49, routes HTTP du module temps et variables (`paie_rh_temps.rs` : RH3b, RH4a, RH4b, RH4c ; base locale de labo).
//! Sans session : 401. Aucun droit `rh.temps.*`, `paie.variables.*` ni `paie.arreter` n'a de rôle par défaut (D-017) :
//! professeur et comptabilité reçoivent 403 sur chaque route de gestion. Les trois routes « moi » (mes périodes, mes
//! variables, contester) répondent à tout compte authentifié sur ses propres données : un compte sans fiche de salarié
//! n'a rien (liste vide ou 404), jamais 403. Les règles sont testées dans `ent-db` (`tests_paie_rh3b.rs`, `tests_paie_rh4*.rs`).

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
async fn temps_et_variables_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip temps et variables HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let d = "2026-12-01";
    let gestion: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/rh/compteurs/regles-acquisition".into(), None),
        (
            "PUT",
            "/rh/compteurs/cp/regle-acquisition".into(),
            Some(json!({
                "du": d, "quantite_mensuelle_milli": 2500, "assimile_absences": true, "source_texte": "s"
            })),
        ),
        (
            "POST",
            "/rh/acquisitions".into(),
            Some(json!({ "mois": d })),
        ),
        (
            "POST",
            format!("/rh/salaries/{id}/compteurs/cp/conges/{id}/decompte"),
            None,
        ),
        (
            "POST",
            format!("/rh/salaries/{id}/compteurs/cp/conges/{id}/recredit"),
            None,
        ),
        ("GET", format!("/rh/salaries/{id}/heures?mois={d}"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/heures"),
            Some(json!({ "le": d, "nature": "complementaire", "duree_centi": 150 })),
        ),
        (
            "POST",
            format!("/rh/heures/{id}/decision"),
            Some(json!({ "accepter": true })),
        ),
        ("POST", format!("/rh/heures/{id}/annulation"), None),
        (
            "POST",
            format!("/rh/regimes-temps/{id}/regularisation"),
            None,
        ),
        ("GET", format!("/rh/salaries/{id}/regularisations"), None),
        (
            "POST",
            format!("/rh/regularisations/{id}/decision"),
            Some(json!({ "accepter": true })),
        ),
        ("GET", "/paie/periodes".into(), None),
        (
            "POST",
            "/paie/periodes".into(),
            Some(json!({ "employeur_id": id, "mois": d })),
        ),
        ("POST", format!("/paie/periodes/{id}/collecte"), None),
        ("GET", format!("/paie/periodes/{id}/variables"), None),
        (
            "POST",
            format!("/paie/periodes/{id}/variables"),
            Some(
                json!({ "salarie_id": id, "rubrique": "retenue", "montant_centimes": 1000, "motif": "avance" }),
            ),
        ),
        (
            "POST",
            format!("/paie/periodes/{id}/validation-variables"),
            None,
        ),
        (
            "POST",
            format!("/paie/variables/{id}/annulation"),
            Some(json!({ "motif": "erreur" })),
        ),
        (
            "POST",
            "/paie/decisions".into(),
            Some(
                json!({ "salarie_id": id, "nature": "prime", "montant_centimes": 10000, "motif": "exceptionnel" }),
            ),
        ),
        ("GET", format!("/paie/periodes/{id}/contestations"), None),
        (
            "POST",
            format!("/paie/contestations/{id}/reponse"),
            Some(json!({ "reponse": "vérifié" })),
        ),
        ("GET", format!("/paie/periodes/{id}/controles"), None),
        (
            "POST",
            format!("/paie/periodes/{id}/anomalies-motivees"),
            Some(json!({ "code": "prime_sans_decision", "salarie_id": id, "motif": "vu" })),
        ),
        ("POST", format!("/paie/periodes/{id}/arret"), None),
        (
            "POST",
            format!("/paie/periodes/{id}/reouverture"),
            Some(json!({ "motif": "oubli" })),
        ),
    ];
    for (m, u, c) in &gestion {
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
    // Routes « moi » : sans session 401 ; un compte sans fiche de salarié n'a rien, jamais 403.
    let moi: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/paie/mes-periodes".into(), None),
        ("GET", format!("/paie/periodes/{id}/mes-variables"), None),
        (
            "POST",
            format!("/paie/variables/{id}/contestation"),
            Some(json!({ "motif": "montant erroné" })),
        ),
    ];
    for (m, u, c) in &moi {
        assert_eq!(
            appel(&app, m, u, None, c.clone()).await,
            StatusCode::UNAUTHORIZED,
            "{m} {u} sans session"
        );
        let s = appel(&app, m, u, Some(cast.prof.token.as_str()), c.clone()).await;
        assert!(
            s.is_success() || s == StatusCode::NOT_FOUND,
            "{m} {u} prof sans fiche : {s}"
        );
    }
}
