//! Socle 49, routes HTTP `/rh/*` (base locale de labo).
//! Sans session : 401. Aucun droit `rh.*` ni `paie.*` n'a de rôle par défaut (RH0, D-017) : professeur et comptabilité, qui
//! n'ont reçu aucun rôle paramétré, reçoivent 403 sur chaque route d'écriture et de lecture de gestion. Seules les routes
//! « moi » (`mon-dossier`, `mes-contrats`, `compteurs/moi`) répondent à tout compte authentifié, sur ses propres données.
//! Les règles (NIR, IBAN à deux personnes, contrats immuables, compteurs en mouvements) sont testées dans `ent-db`
//! (`tests_paie_rh*.rs`).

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
async fn rh_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip RH HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let d = "2026-12-01";
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/rh/employeurs".into(), None),
        (
            "POST",
            "/rh/employeurs".into(),
            Some(json!({ "raison_sociale": "OGEC", "siret": "12345678901234" })),
        ),
        ("GET", "/rh/salaries".into(), None),
        (
            "POST",
            "/rh/salaries".into(),
            Some(json!({ "agent_id": id, "employeur_id": id, "matricule": "M1", "nir": "x" })),
        ),
        ("GET", format!("/rh/salaries/{id}"), None),
        (
            "PUT",
            format!("/rh/employeurs/{id}/conges"),
            Some(json!({ "mode": "ouvres" })),
        ),
        ("POST", format!("/rh/salaries/{id}/nir/lecture"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/iban"),
            Some(json!({ "iban": "x" })),
        ),
        ("POST", format!("/rh/salaries/{id}/iban/lecture"), None),
        ("GET", "/rh/iban-demandes".into(), None),
        (
            "POST",
            format!("/rh/iban-demandes/{id}/decision"),
            Some(json!({ "accepter": true })),
        ),
        ("GET", "/rh/pieces-attendues?type_contrat=cdi".into(), None),
        (
            "PUT",
            "/rh/pieces-attendues".into(),
            Some(json!({ "type_contrat": "cdi", "pieces": [] })),
        ),
        (
            "POST",
            format!("/rh/salaries/{id}/pieces"),
            Some(json!({ "nature_piece": "rib", "document_id": id })),
        ),
        ("DELETE", format!("/rh/salaries/{id}/pieces/{id}"), None),
        ("GET", format!("/rh/salaries/{id}/documents"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/documents"),
            Some(json!({
                "titre": "Diplôme",
                "fichier": { "nom": "d.pdf", "mime_type": "application/pdf", "contenu_base64": "JVBERi0x" }
            })),
        ),
        ("GET", format!("/rh/salaries/{id}/dossier"), None),
        ("GET", format!("/rh/salaries/{id}/contrats"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/contrats"),
            Some(
                json!({ "type_contrat": "cdi", "du": d, "terme_imprecis": false, "quotite_bps": 10000 }),
            ),
        ),
        ("POST", "/rh/contrats/actualiser".into(), None),
        (
            "POST",
            format!("/rh/contrats/{id}/signature"),
            Some(json!({ "signe_salarie_le": d, "signe_employeur_le": d })),
        ),
        ("POST", format!("/rh/contrats/{id}/annulation"), None),
        (
            "POST",
            format!("/rh/contrats/{id}/avenants"),
            Some(json!({ "effet_le": d, "objet": "quotité" })),
        ),
        (
            "POST",
            format!("/rh/avenants/{id}/signature"),
            Some(json!({ "signe_le": d })),
        ),
        ("GET", format!("/rh/contrats/{id}/remunerations"), None),
        (
            "POST",
            format!("/rh/contrats/{id}/remunerations"),
            Some(json!({ "du": d, "salaire_base_mensuel_centimes": 200000 })),
        ),
        (
            "POST",
            format!("/rh/contrats/{id}/essai-renouvele"),
            Some(json!({ "nouvelle_fin": d })),
        ),
        (
            "POST",
            format!("/rh/contrats/{id}/fin"),
            Some(json!({ "fin_le": d, "motif": "demission" })),
        ),
        ("GET", "/rh/echeances".into(), None),
        ("GET", "/rh/compteurs/types".into(), None),
        (
            "POST",
            "/rh/compteurs/types".into(),
            Some(json!({ "code": "cp", "libelle": "CP", "unite": "jours" })),
        ),
        ("GET", format!("/rh/salaries/{id}/compteurs"), None),
        (
            "POST",
            format!("/rh/salaries/{id}/compteurs/cp/mouvements"),
            Some(json!({ "origine": "acquisition", "date": d, "quantite_milli": 2500 })),
        ),
        ("GET", format!("/rh/contrats/{id}/regime-temps"), None),
        (
            "PUT",
            format!("/rh/contrats/{id}/regime-temps"),
            Some(json!({ "du": d, "annualise": false })),
        ),
        ("GET", "/rh/parametres".into(), None),
        ("GET", "/rh/parametres/smic_horaire".into(), None),
        (
            "POST",
            "/rh/parametres-employeur".into(),
            Some(
                json!({ "employeur_id": id, "code": "x", "valeur": 1, "du": d, "source_texte": "s" }),
            ),
        ),
        (
            "POST",
            format!("/rh/parametres-employeur/{id}/validation"),
            None,
        ),
        ("DELETE", format!("/rh/parametres-employeur/{id}"), None),
        ("GET", format!("/rh/employeurs/{id}/parametres"), None),
        (
            "GET",
            format!("/rh/employeurs/{id}/versions-referentiels"),
            None,
        ),
    ];
    // Routes « moi » : tout compte authentifié, ses propres données seulement.
    let moi = ["/rh/mon-dossier", "/rh/mes-contrats", "/rh/compteurs/moi"];
    for u in moi {
        assert_eq!(
            appel(&app, "GET", u, None, None).await,
            StatusCode::UNAUTHORIZED,
            "GET {u} sans session"
        );
        let s = appel(&app, "GET", u, Some(cast.prof.token.as_str()), None).await;
        // Un compte sans fiche de salarié n'a rien à voir (404 ou liste vide), jamais 401 ni 403.
        assert!(
            s.is_success() || s == StatusCode::NOT_FOUND,
            "GET {u} prof : {s}"
        );
    }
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
