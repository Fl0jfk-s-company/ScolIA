//! Routes ajoutées autour de l'absence et du personnel : accès (401, 403) et chemin nominal (base locale).

use super::tests_l3::{appel, etat, inscrire};
use super::*;
use axum::http::StatusCode;
use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn suites_d_absence_et_manques_du_personnel() {
    let Some((state, _ent)) = etat().await else {
        eprintln!("skip suites d'absence : ENT_DATABASE_URL");
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let parent = inscrire(&app, etab, "parent").await;
    let jour = (chrono::Utc::now() + Duration::days(20))
        .date_naive()
        .to_string();
    let (st, b) = appel(
        &app,
        "POST",
        "/personnels/absences",
        Some(&prof.jeton),
        Some(json!({"nature_code": "maladie", "debut": jour, "fin": jour})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{b}");
    let id = b["absences"][0]["id"].as_str().unwrap().to_string();

    // Engagements touchés et message aux familles.
    let (st, b) = appel(
        &app,
        "GET",
        &format!("/personnels/absences/{id}/engagements"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let avis = format!("/personnels/absences/{id}/avis-familles");
    let (st, _) = appel(&app, "GET", &avis, None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    for c in [&prof, &parent] {
        let (st, _) = appel(&app, "GET", &avis, Some(&c.jeton), None).await;
        assert!(
            st == StatusCode::FORBIDDEN || st == StatusCode::NOT_FOUND,
            "{st}"
        );
    }
    let (st, b) = appel(&app, "GET", &avis, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["a_prevenir"], 0);
    assert!(!b["corps"].as_str().unwrap().contains("maladie"));
    let (st, b) = appel(
        &app,
        "POST",
        &avis,
        Some(&dir.jeton),
        Some(json!({"titre": "Rendez-vous", "corps": "Bonjour, message de test."})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "{b}");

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
    let (st, b) = appel(
        &app,
        "POST",
        &format!("{rsv}/{did}/reponses"),
        Some(&prof.jeton),
        Some(json!({"reponses": [[creneau, true]]})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b[0]["creneaux"][0]["reponses"].as_array().unwrap().len(), 1);
    let (st, b) = appel(
        &app,
        "POST",
        &format!("{rsv}/{did}/choix"),
        Some(&dir.jeton),
        Some(json!({"creneau_id": creneau, "user_id": prof.id})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b[0]["etat"], "close");
    let (st, b) = appel(
        &app,
        "POST",
        &format!("{rsv}/{did}/annulation"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");

    // Conservation des demandes : réglable par la direction, une demande ancienne est purgée.
    let reglage = format!("{rsv}/reglage");
    let (st, _) = appel(
        &app,
        "PUT",
        &reglage,
        Some(&prof.jeton),
        Some(json!({"annees_apres": 0})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "GET", &reglage, Some(&dir.jeton), None).await;
    assert_eq!(
        (st, b["annees_apres"].as_i64()),
        (StatusCode::OK, Some(1)),
        "{b}"
    );
    let (st, b) = appel(
        &app,
        "PUT",
        &reglage,
        Some(&dir.jeton),
        Some(json!({"annees_apres": 2})),
    )
    .await;
    assert_eq!(
        (st, b["annees_apres"].as_i64()),
        (StatusCode::OK, Some(2)),
        "{b}"
    );

    // Import de la liste du personnel : aperçu sans écriture, création, puis rien à refaire.
    let tableau = "Nom;Prénom;Courriel\nImport;Alice;alice.import@ent.lab\n;Sans;x@ent.lab";
    let (st, _) = appel(
        &app,
        "POST",
        "/personnels/import",
        Some(&prof.jeton),
        Some(json!({"contenu": tableau})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(
        &app,
        "POST",
        "/personnels/import",
        Some(&dir.jeton),
        Some(json!({"contenu": tableau})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(
        (b["crees"].as_u64(), b["erreurs"].as_u64()),
        (Some(1), Some(1)),
        "{b}"
    );
    let (st, b) = appel(
        &app,
        "POST",
        "/personnels/import",
        Some(&dir.jeton),
        Some(json!({"contenu": tableau, "appliquer": true})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["crees"], 1, "{b}");
    let (st, b) = appel(
        &app,
        "POST",
        "/personnels/import",
        Some(&dir.jeton),
        Some(json!({"contenu": tableau, "appliquer": true})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(
        (b["crees"].as_u64(), b["deja_presents"].as_u64()),
        (Some(0), Some(1)),
        "{b}"
    );

    // « Qui appeler ? » : lu par le personnel, jamais par les familles ; écrit par qui gère les personnels.
    let tel = "/personnels/telephones";
    let entree = json!({"libelle": "Vie scolaire", "categorie": "service", "poste": "214"});
    let (st, _) = appel(&app, "GET", tel, Some(&parent.jeton), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(&app, "POST", tel, Some(&prof.jeton), Some(entree.clone())).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "POST", tel, Some(&dir.jeton), Some(entree.clone())).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let nid = b[0]["id"].as_str().unwrap().to_string();
    let (st, _) = appel(&app, "POST", tel, Some(&dir.jeton), Some(entree)).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, b) = appel(&app, "GET", tel, Some(&prof.jeton), None).await;
    assert_eq!(
        (st, b.as_array().map(Vec::len)),
        (StatusCode::OK, Some(1)),
        "{b}"
    );
    let (st, b) = appel(&app, "POST", &format!("{tel}/import"), Some(&dir.jeton),
        Some(json!({"contenu": "Libellé;Catégorie;Poste\nVie scolaire;service;215\nInfirmerie;service;220"}))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(
        (b["ajoutes"].as_u64(), b["mis_a_jour"].as_u64()),
        (Some(1), Some(1)),
        "{b}"
    );
    let (st, b) = appel(
        &app,
        "DELETE",
        &format!("{tel}/{nid}"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(
        (st, b.as_array().map(Vec::len)),
        (StatusCode::OK, Some(1)),
        "{b}"
    );
}
