//! Messagerie M3, côté HTTP (base locale) : les routes `/messagerie/boites` relaient `ent-db` sans règle propre.
//! Les scénarios métier (membres relus, boîtes C3, notes internes, transferts) sont dans `ent-db`
//! (`tests_messagerie_m3`) ; ici : authentification (401), droit de création (direction oui, parent non),
//! paramétrage et horaires de bout en bout, cloisonnement entre deux établissements (même refus qu'un identifiant
//! inexistant), validation du filtre de la file.

use super::tests_l3::{appel, etat};
use super::*;
use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn boites_http_droits_parametrage_et_cloisonnement() {
    let Some((state, ent)) = etat().await else {
        eprintln!("skip M3 HTTP: ENT_DATABASE_URL");
        return;
    };
    let app = app(state);
    let a = ent.seed_labo_cast().await.expect("établissement A");
    let b = ent.seed_labo_cast().await.expect("établissement B");

    // Sans session : refus.
    let (st, _) = appel(&app, "GET", "/messagerie/boites", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = appel(
        &app,
        "POST",
        "/messagerie/boites",
        None,
        Some(json!({"code": "vie_scolaire", "catalogue": true})),
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    // Un parent ne crée pas de boîte.
    let (st, _) = appel(
        &app,
        "POST",
        "/messagerie/boites",
        Some(&a.parent_lea.token),
        Some(json!({"code": "secretariat", "catalogue": true})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Témoin : la direction crée la boîte du catalogue.
    let (st, boite) = appel(
        &app,
        "POST",
        "/messagerie/boites",
        Some(&a.direction.token),
        Some(json!({"code": "secretariat", "catalogue": true, "delai_vise_jours": 3})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "création : {boite}");
    let id = boite["id"].as_str().expect("id de boîte").to_string();
    assert_eq!(boite["code"], "secretariat");

    // Paramétrage : un texte vide efface, un texte absent ne touche pas.
    let (st, p) = appel(
        &app,
        "POST",
        &format!("/messagerie/boites/{id}/parametres"),
        Some(&a.direction.token),
        Some(json!({"message_accueil": "Bonjour, nous répondons sous trois jours.", "reponse_auto": "Hors horaires."})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "paramètres : {p}");
    assert_eq!(
        p["message_accueil"],
        "Bonjour, nous répondons sous trois jours."
    );
    let (st, p) = appel(
        &app,
        "POST",
        &format!("/messagerie/boites/{id}/parametres"),
        Some(&a.direction.token),
        Some(json!({"reponse_auto": ""})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(p["reponse_auto"].is_null(), "effacée : {p}");
    assert_eq!(
        p["message_accueil"], "Bonjour, nous répondons sous trois jours.",
        "intacte"
    );

    // Horaires : lundi 8 h - 12 h.
    let (st, _) = appel(
        &app,
        "PUT",
        &format!("/messagerie/boites/{id}/horaires"),
        Some(&a.direction.token),
        Some(json!({"horaires": [{"jour_iso": 1, "debut": "08:00:00", "fin": "12:00:00"}]})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Le parent ne paramètre pas, ne lit ni la file ni les membres.
    for (m, u, c) in [
        (
            "POST",
            format!("/messagerie/boites/{id}/parametres"),
            Some(json!({"actif": false})),
        ),
        ("GET", format!("/messagerie/boites/{id}/file"), None),
        ("GET", format!("/messagerie/boites/{id}/membres"), None),
    ] {
        let (st, _) = appel(&app, m, &u, Some(&a.parent_lea.token), c).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m} {u}");
    }

    // Filtre de statut inconnu : requête invalide (la direction n'est pas membre : on teste la forme avant le droit).
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/messagerie/boites/{id}/file?statut=n_importe_quoi"),
        Some(&a.direction.token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Cloisonnement : la direction de B reçoit la même réponse pour la boîte de A et pour un identifiant inexistant.
    let (st_a, corps_a) = appel(
        &app,
        "POST",
        &format!("/messagerie/boites/{id}/parametres"),
        Some(&b.direction.token),
        Some(json!({"actif": false})),
    )
    .await;
    let (st_x, corps_x) = appel(
        &app,
        "POST",
        &format!("/messagerie/boites/{}/parametres", Uuid::new_v4()),
        Some(&b.direction.token),
        Some(json!({"actif": false})),
    )
    .await;
    assert!(st_a.is_client_error(), "refus attendu : {st_a}");
    assert_eq!(st_a, st_x);
    assert_eq!(corps_a, corps_x);

    // La boîte de A n'a pas été touchée.
    let (st, liste) = appel(
        &app,
        "GET",
        "/messagerie/boites",
        Some(&a.direction.token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let trouvee = liste
        .as_array()
        .expect("liste")
        .iter()
        .find(|x| x["id"] == id.as_str())
        .cloned();
    assert_eq!(trouvee.expect("boîte listée")["actif"], true);
}
