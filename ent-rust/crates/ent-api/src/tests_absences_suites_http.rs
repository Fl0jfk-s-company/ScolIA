//! Routes ajoutées autour de l'absence et des démarches : accès (401, 403) et chemin nominal (base locale).

use super::tests_l3::{appel, etat, inscrire};
use super::*;
use axum::http::StatusCode;
use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn suites_d_absence_et_demarches_ouvertes() {
    let Some((state, _ent)) = etat().await else {
        eprintln!("skip suites d'absence : ENT_DATABASE_URL");
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let parent = inscrire(&app, etab, "parent").await;
    let jour = (chrono::Utc::now() + Duration::days(20)).date_naive().to_string();
    let (st, b) = appel(&app, "POST", "/personnels/absences", Some(&prof.jeton),
        Some(json!({"nature_code": "maladie", "debut": jour, "fin": jour}))).await;
    assert_eq!(st, StatusCode::CREATED, "{b}");
    let id = b["absences"][0]["id"].as_str().unwrap().to_string();

    // Engagements touchés et message aux familles.
    let (st, b) = appel(&app, "GET", &format!("/personnels/absences/{id}/engagements"), Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let avis = format!("/personnels/absences/{id}/avis-familles");
    let (st, _) = appel(&app, "GET", &avis, None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    for c in [&prof, &parent] {
        let (st, _) = appel(&app, "GET", &avis, Some(&c.jeton), None).await;
        assert!(st == StatusCode::FORBIDDEN || st == StatusCode::NOT_FOUND, "{st}");
    }
    let (st, b) = appel(&app, "GET", &avis, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["a_prevenir"], 0);
    assert!(!b["corps"].as_str().unwrap().contains("maladie"));
    let (st, b) = appel(&app, "POST", &avis, Some(&dir.jeton),
        Some(json!({"titre": "Rendez-vous", "corps": "Bonjour, message de test."}))).await;
    assert_eq!(st, StatusCode::CONFLICT, "{b}");

    // Réglage des démarches.
    for c in [&prof, &parent] {
        let (st, _) = appel(&app, "GET", "/demandes/parametrage", Some(&c.jeton), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = appel(&app, "POST", "/demandes/parametrage/conseillees", Some(&c.jeton), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    let (st, b) = appel(&app, "POST", "/demandes/parametrage/conseillees", Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert!(b["natures"].as_array().unwrap().iter().all(|n| n["actif"] == true), "{b}");
    let code = b["natures"][0]["code"].as_str().unwrap().to_string();
    let (st, b) = appel(&app, "PUT", &format!("/demandes/parametrage/natures/{code}"), Some(&dir.jeton),
        Some(json!({"actif": false, "publics": []}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["natures"][0]["actif"], false);
    let (st, b) = appel(&app, "PUT", &format!("/demandes/parametrage/natures/{code}"), Some(&dir.jeton),
        Some(json!({"actif": true, "publics": ["inconnu"]}))).await;
    assert!(st.is_client_error(), "{st} {b}");
    let (st, b) = appel(&app, "GET", "/demandes/guichet", Some(&prof.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert!(!b["natures"].as_array().unwrap().is_empty(), "{b}");

    // Remplacement de surveillants : créer, répondre, retenir ; un parent n'y accède pas.
    let rsv = "/personnels/remplacements-surveillants";
    let (st, _) = appel(&app, "GET", rsv, Some(&parent.jeton), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let limite = (chrono::Utc::now() + Duration::days(3)).to_rfc3339();
    let demande = json!({"jour": jour, "remplace": "M. Dupont", "mission": "Étude", "limite": limite,
        "creneaux": [{"debut": "08:00:00", "fin": "12:00:00"}], "destinataires": [prof.id]});
    let (st, _) = appel(&app, "POST", rsv, Some(&prof.jeton), Some(demande.clone())).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "POST", rsv, Some(&dir.jeton), Some(demande)).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let did = b[0]["id"].as_str().unwrap().to_string();
    let creneau = b[0]["creneaux"][0]["id"].as_str().unwrap().to_string();
    let (st, b) = appel(&app, "POST", &format!("{rsv}/{did}/reponses"), Some(&prof.jeton),
        Some(json!({"reponses": [[creneau, true]]}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b[0]["creneaux"][0]["reponses"].as_array().unwrap().len(), 1);
    let (st, b) = appel(&app, "POST", &format!("{rsv}/{did}/choix"), Some(&dir.jeton),
        Some(json!({"creneau_id": creneau, "user_id": prof.id}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b[0]["etat"], "close");
    let (st, b) = appel(&app, "POST", &format!("{rsv}/{did}/annulation"), Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");

    // Import de la liste du personnel : aperçu sans écriture, création, puis rien à refaire.
    let tableau = "Nom;Prénom;Courriel\nImport;Alice;alice.import@ent.lab\n;Sans;x@ent.lab";
    let (st, _) = appel(&app, "POST", "/personnels/import", Some(&prof.jeton), Some(json!({"contenu": tableau}))).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "POST", "/personnels/import", Some(&dir.jeton), Some(json!({"contenu": tableau}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!((b["crees"].as_u64(), b["erreurs"].as_u64()), (Some(1), Some(1)), "{b}");
    let (st, b) = appel(&app, "POST", "/personnels/import", Some(&dir.jeton), Some(json!({"contenu": tableau, "appliquer": true}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["crees"], 1, "{b}");
    let (st, b) = appel(&app, "POST", "/personnels/import", Some(&dir.jeton), Some(json!({"contenu": tableau, "appliquer": true}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!((b["crees"].as_u64(), b["deja_presents"].as_u64()), (Some(0), Some(1)), "{b}");
}
