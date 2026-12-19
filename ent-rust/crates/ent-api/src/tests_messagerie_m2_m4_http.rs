//! Messagerie M2 et M4, côté HTTP (base locale) : `/messagerie/matrice`, `/destinataires`, `/lots`, `/modeles`,
//! `/brouillons`, et le **cloisonnement du message téléphonique** de M3 (élève et appelant d'un autre
//! établissement). Les scénarios métier sont dans `ent-db` (`tests_messagerie_m2`, `_m3`, `_m4`).

use super::tests_l3::{appel, etat};
use super::*;
use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn m2_m4_http_droits_brouillons_modeles_et_cloisonnement() {
    let Some((state, ent)) = etat().await else {
        eprintln!("skip M2/M4 HTTP: ENT_DATABASE_URL");
        return;
    };
    let app = app(state);
    let a = ent.seed_labo_cast().await.expect("établissement A");
    let b = ent.seed_labo_cast().await.expect("établissement B");
    let (dir, parent) = (&a.direction.token, &a.parent_lea.token);

    // Sans session : refus.
    for (m, u) in [
        ("GET", "/messagerie/matrice"),
        ("GET", "/messagerie/brouillons"),
        ("GET", "/messagerie/modeles"),
    ] {
        let (st, _) = appel(&app, m, u, None, None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "{m} {u}");
    }

    // Réglages : défaut lisible, modification réservée (parent refusé), valeur inconnue refusée, témoin accepté.
    let (st, defaut) = appel(&app, "GET", "/messagerie/matrice", Some(parent), None).await;
    assert_eq!(st, StatusCode::OK, "{defaut}");
    let corps = json!({
        "familles_vers_professeurs": true, "familles_vers_direction": true, "eleves_vers_professeurs": true,
        "eleves_vers_eleves": "delegues", "aesh_vers_familles": "repondre",
        "secretariat_vers_majeurs": true, "pieces_familles": false
    });
    let (st, _) = appel(
        &app,
        "PUT",
        "/messagerie/matrice",
        Some(parent),
        Some(corps.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let mut mauvais = corps.clone();
    mauvais["eleves_vers_eleves"] = json!("tout_le_monde");
    let (st, _) = appel(&app, "PUT", "/messagerie/matrice", Some(dir), Some(mauvais)).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, r) = appel(&app, "PUT", "/messagerie/matrice", Some(dir), Some(corps)).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["eleves_vers_eleves"], "delegues");
    // Le réglage de A ne change pas celui de B.
    let (_, rb) = appel(
        &app,
        "GET",
        "/messagerie/matrice",
        Some(&b.direction.token),
        None,
    )
    .await;
    assert_eq!(rb["eleves_vers_eleves"], defaut["eleves_vers_eleves"]);

    // Brouillons personnels : enregistrer, lister, l'autre compte ne le voit pas, supprimer.
    let (st, br) = appel(
        &app,
        "POST",
        "/messagerie/brouillons",
        Some(dir),
        Some(json!({"eleve_id": a.eleve_lea_id, "sujet": "Brouillon", "corps": "À finir"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{br}");
    let bid = br["id"].as_str().expect("id").to_string();
    let (_, liste) = appel(&app, "GET", "/messagerie/brouillons", Some(dir), None).await;
    assert!(liste
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["id"] == bid.as_str()));
    let (_, autre) = appel(
        &app,
        "GET",
        "/messagerie/brouillons",
        Some(&a.cpe.token),
        None,
    )
    .await;
    assert!(
        !autre
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == bid.as_str()),
        "brouillon d'autrui"
    );
    let (st, _) = appel(
        &app,
        "DELETE",
        &format!("/messagerie/brouillons/{bid}"),
        Some(&a.cpe.token),
        None,
    )
    .await;
    assert!(
        st.is_client_error(),
        "suppression par un autre compte : {st}"
    );
    let (st, _) = appel(
        &app,
        "DELETE",
        &format!("/messagerie/brouillons/{bid}"),
        Some(dir),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Modèles : portée inconnue ou boîte sans identifiant refusées ; modèle personnel créé puis visible du seul auteur.
    let modele = |portee: &str| json!({"titre": "Retard", "sujet": "Retard", "corps": "Bonjour", "portee": portee});
    for portee in ["inconnue", "boite"] {
        let (st, _) = appel(
            &app,
            "POST",
            "/messagerie/modeles",
            Some(dir),
            Some(modele(portee)),
        )
        .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "portée {portee}");
    }
    let (st, m) = appel(
        &app,
        "POST",
        "/messagerie/modeles",
        Some(dir),
        Some(modele("personnel")),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{m}");
    let (_, vus) = appel(&app, "GET", "/messagerie/modeles", Some(dir), None).await;
    assert!(vus.as_array().unwrap().iter().any(|x| x["id"] == m["id"]));
    let (_, vus_cpe) = appel(&app, "GET", "/messagerie/modeles", Some(&a.cpe.token), None).await;
    assert!(
        !vus_cpe
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == m["id"]),
        "modèle personnel d'autrui"
    );

    // Aperçu d'un lot : un élève d'un autre établissement ne produit aucun fil, comme un élève inexistant.
    let apercu = |eleve: Uuid| json!({"eleves": [eleve], "sujet": "Réunion", "corps": "Bonjour"});
    let (st_b, corps_b) = appel(
        &app,
        "POST",
        "/messagerie/lots/apercu",
        Some(dir),
        Some(apercu(b.eleve_lea_id)),
    )
    .await;
    let (st_x, corps_x) = appel(
        &app,
        "POST",
        "/messagerie/lots/apercu",
        Some(dir),
        Some(apercu(Uuid::new_v4())),
    )
    .await;
    assert_eq!(
        (st_b, &corps_b),
        (st_x, &corps_x),
        "élève d'un autre établissement ≠ élève inexistant"
    );
    let (st, ap) = appel(
        &app,
        "POST",
        "/messagerie/lots/apercu",
        Some(dir),
        Some(apercu(a.eleve_lea_id)),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "témoin : {ap}");

    // Message téléphonique (M3) : l'élève d'un autre établissement est refusé comme un élève inexistant,
    // et rien n'est créé chez B.
    let (st, boite) = appel(
        &app,
        "POST",
        "/messagerie/boites",
        Some(dir),
        Some(json!({"code": "vie_scolaire", "catalogue": true})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{boite}");
    let tel = |eleve: Uuid| {
        json!({"boite_id": boite["id"], "eleve_id": eleve, "appelant_libelle": "Mme X",
               "motif_code": "information", "rappel_demande": false, "texte": "Merci de rappeler."})
    };
    let (st, t) = appel(
        &app,
        "POST",
        "/messagerie/messages-telephoniques",
        Some(dir),
        Some(tel(a.eleve_lea_id)),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "témoin : {t}");
    let (st_b, corps_b) = appel(
        &app,
        "POST",
        "/messagerie/messages-telephoniques",
        Some(dir),
        Some(tel(b.eleve_lea_id)),
    )
    .await;
    let (st_x, corps_x) = appel(
        &app,
        "POST",
        "/messagerie/messages-telephoniques",
        Some(dir),
        Some(tel(Uuid::new_v4())),
    )
    .await;
    assert!(st_b.is_client_error(), "refus attendu : {st_b} {corps_b}");
    assert_eq!((st_b, &corps_b), (st_x, &corps_x));
    // Appelant (fiche personne) inconnu de l'établissement : refusé proprement (jamais une erreur serveur).
    let mut avec_appelant = tel(a.eleve_lea_id);
    avec_appelant["appelant_personne_id"] = json!(Uuid::new_v4());
    let (st, corps) = appel(
        &app,
        "POST",
        "/messagerie/messages-telephoniques",
        Some(dir),
        Some(avec_appelant),
    )
    .await;
    assert!(st.is_client_error(), "appelant inconnu : {st} {corps}");
}
