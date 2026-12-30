//! Socle 2, lot S2-1 : routes du dossier élève et des personnes (HTTP, base
//! locale de labo). Codes de retour, minimisation famille, effet immédiat de la
//! suspension, isolation entre établissements.

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ent_types::dossier::{FicheEleveDto, PersonneDto, ResponsableDto};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn etat() -> Option<AppState> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    let ent = PgEnt::connect(&url).await.ok()?;
    ent.migrate().await.ok()?;
    Some(AppState::nouveau(ent))
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: &str,
    corps: Option<Value>,
) -> (StatusCode, String) {
    let b = Request::builder()
        .method(methode)
        .uri(uri)
        .header("authorization", format!("Bearer {jeton}"));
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
    (st, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn dossier_routes_droits_minimisation_suspension_isolation() {
    let Some(state) = etat().await else {
        eprintln!("skip S2-1 HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let autre = state.ent.seed_labo_cast().await.expect("cast B");
    let app = app(state);
    let harry = cast.eleve_lea_id;
    let dir = cast.direction.token.as_str();
    let parent = cast.parent_lea.token.as_str();

    // Création d'une personne sans e-mail : 201 (direction), 403 (prof, parent).
    let corps = json!({ "nom": "Potter", "prenom": "James", "telephone": "06 11 22 33 44" });
    for jeton in [cast.prof.token.as_str(), parent] {
        let (st, _) = appel(
            &app,
            "POST",
            "/dossier/personnes",
            jeton,
            Some(corps.clone()),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    let (st, txt) = appel(&app, "POST", "/dossier/personnes", dir, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{txt}");
    let pere: PersonneDto = serde_json::from_str(&txt).unwrap();
    assert!(!pere.a_compte);
    // Saisie invalide → 400 ; personne d'un autre établissement → 404.
    let (st, _) = appel(
        &app,
        "POST",
        "/dossier/personnes",
        dir,
        Some(json!({ "nom": " " })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/dossier/personnes/{}", pere.id),
        &autre.direction.token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Lien au père (foyer distinct), puis doublon → 409.
    let lien = json!({ "personne_id": pere.id, "lien": "père", "autorite_parentale": true,
                       "peut_voir_notes": true, "peut_voir_vs": true });
    let uri = format!("/dossier/eleves/{harry}/responsables");
    let (st, txt) = appel(&app, "POST", &uri, dir, Some(lien.clone())).await;
    assert_eq!(st, StatusCode::CREATED, "{txt}");
    let (st, _) = appel(&app, "POST", &uri, dir, Some(lien)).await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Fiche : direction voit coordonnées et actions ; parent voit le père sans coordonnées.
    let (st, txt) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{harry}/fiche"),
        dir,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let f: FicheEleveDto = serde_json::from_str(&txt).unwrap();
    assert!(f
        .responsables
        .iter()
        .any(|r| r.personne.id == pere.id && r.personne.telephone.is_some()));
    assert!(f.actions.iter().any(|a| a.code == "personnes.gerer"));
    let (st, txt) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{harry}/fiche"),
        parent,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let f: FicheEleveDto = serde_json::from_str(&txt).unwrap();
    let vu = f
        .responsables
        .iter()
        .find(|r| r.personne.id == pere.id)
        .unwrap();
    assert_eq!(vu.personne.telephone, None);
    assert!(f.actions.is_empty() && f.alertes.is_empty());
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{harry}/fiche"),
        &cast.parent_tom.token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{harry}/chronologie"),
        parent,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Suspension du lien de la mère : 403 administratif, 200 direction, puis la
    // mère perd l'accès aux routes existantes ET nouvelles ; rétablissement.
    let (_, txt) = appel(&app, "GET", &uri, dir, None).await;
    let resp: Vec<ResponsableDto> = serde_json::from_str(&txt).unwrap();
    let mere = resp
        .iter()
        .find(|r| r.personne.a_compte && r.lien != "père")
        .unwrap();
    let susp = format!("/dossier/liens/{}/suspendre", mere.lien_id);
    let motif = json!({ "motif": "Ordonnance du juge", "reference": "JAF-1" });
    let (st, _) = appel(
        &app,
        "POST",
        &susp,
        &cast.administratif.token,
        Some(motif.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, txt) = appel(&app, "POST", &susp, dir, Some(motif.clone())).await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let (st, _) = appel(&app, "POST", &susp, dir, Some(motif)).await;
    assert_eq!(st, StatusCode::CONFLICT);
    for route in [
        format!("/eleves/{harry}"),
        format!("/eleves/{harry}/dossier"),
        format!("/dossier/eleves/{harry}/fiche"),
        format!("/dossier/eleves/{harry}/responsables"),
    ] {
        let (st, _) = appel(&app, "GET", &route, parent, None).await;
        assert!(
            st == StatusCode::NOT_FOUND || st == StatusCode::FORBIDDEN,
            "{route} doit être refusé après suspension : {st}"
        );
    }
    let (st, txt) = appel(&app, "GET", "/famille/enfants", parent, None).await;
    if st == StatusCode::OK {
        assert!(
            !txt.contains(&harry.to_string()),
            "enfant masqué après suspension"
        );
    }
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/dossier/liens/{}/retablir", mere.lien_id),
        dir,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{harry}/fiche"),
        parent,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Payeurs : parts ≠ 100 → 400 ; compta autorisée ; prof refusé.
    let pere_lien = resp
        .iter()
        .find(|r| r.personne.id == pere.id)
        .unwrap()
        .lien_id;
    let uri_p = format!("/dossier/eleves/{harry}/payeurs");
    let (st, _) = appel(
        &app,
        "PUT",
        &uri_p,
        &cast.prof.token,
        Some(json!({ "payeurs": [] })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "PUT",
        &uri_p,
        &cast.compta.token,
        Some(json!({ "payeurs": [{ "lien_id": mere.lien_id, "part": 70 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Le père n'a pas de foyer : refusé comme payeur.
    let (st, _) = appel(&app, "PUT", &uri_p, &cast.compta.token,
        Some(json!({ "payeurs": [{ "lien_id": mere.lien_id, "part": 50 }, { "lien_id": pere_lien, "part": 50 }] }))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(
        &app,
        "PUT",
        &uri_p,
        &cast.compta.token,
        Some(json!({ "payeurs": [{ "lien_id": mere.lien_id, "part": 100 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Fusion : 403 administratif ; aller-retour par la direction.
    let (_, txt) = appel(
        &app,
        "POST",
        "/dossier/personnes",
        dir,
        Some(json!({ "nom": "Potter", "prenom": "Jamie" })),
    )
    .await;
    let dup: PersonneDto = serde_json::from_str(&txt).unwrap();
    let corps = json!({ "source_id": dup.id, "cible_id": pere.id, "motif": "Doublon" });
    let (st, _) = appel(
        &app,
        "POST",
        "/dossier/fusions",
        &cast.administratif.token,
        Some(corps.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, txt) = appel(&app, "POST", "/dossier/fusions", dir, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{txt}");
    let id = serde_json::from_str::<Value>(&txt).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/dossier/fusions/{id}/annuler"),
        dir,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/dossier/fusions/{id}/annuler"),
        &autre.direction.token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND, "fusion d'un autre établissement");
}

/// Lot A1 (HTTP) : interdictions (consigne pour la vie scolaire, motif pour la direction,
/// refus aux familles et à la comptabilité), raisons de masquage de la fiche, tableau des
/// conflits d'intérêts réservé à la direction.
#[tokio::test]
async fn a1_http_interdictions_masquages_et_conflits() {
    let Some(state) = etat().await else {
        eprintln!("skip A1 HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let eleve = cast.eleve_lea_id;
    let dir = cast.direction.token.as_str();
    let cpe = cast.cpe.token.as_str();
    let parent = cast.parent_lea.token.as_str();
    let compta = cast.compta.token.as_str();
    let uri = format!("/dossier/eleves/{eleve}/interdictions");
    let motif = "Motif très sensible A1 HTTP";

    // Corps invalide → 400 ; pose refusée à la vie scolaire (pas de `remise.interdire`) → 403.
    let corps = json!({ "personne_libelle": "M. Inconnu A1", "objet": ["remise"],
        "fondement": "ordonnance_protection", "motif": motif,
        "consigne": "Ne pas remettre ; prévenir la direction" });
    let (st, _) = appel(
        &app,
        "POST",
        &uri,
        dir,
        Some(json!({ "objet": [], "fondement": "x", "consigne": "y" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(&app, "POST", &uri, cpe, Some(corps.clone())).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, txt) = appel(&app, "POST", &uri, dir, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{txt}");
    let id: Uuid = serde_json::from_str(&txt).unwrap();

    // Vie scolaire : consigne et fondement (F3), pas le motif. Direction : motif.
    let (st, txt) = appel(&app, "GET", &uri, cpe, None).await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    assert!(txt.contains("Ne pas remettre") && txt.contains("ordonnance_protection"));
    assert!(!txt.contains(motif) && !txt.contains("enc:v1:"));
    let (st, txt) = appel(&app, "GET", &uri, dir, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(txt.contains(motif));
    // Familles, comptabilité : refusé.
    for jeton in [parent, compta] {
        let (st, _) = appel(&app, "GET", &uri, jeton, None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    // La fiche porte l'interdiction à la vie scolaire (pas à la famille) et les raisons de masquage.
    let (st, txt) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{eleve}/fiche"),
        cpe,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let fiche: FicheEleveDto = serde_json::from_str(&txt).unwrap();
    assert_eq!(fiche.interdictions.len(), 1);
    assert!(fiche.interdictions[0].motif.is_none());
    let f2 = fiche
        .masquages
        .iter()
        .find(|m| m.groupe == "F2")
        .expect("F2 expliqué");
    assert_eq!(f2.raison, "droit_manquant");
    assert_eq!(
        f2.action_a_demander.as_deref(),
        Some("responsables.adresses.lire")
    );
    let (st, txt) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{eleve}/fiche"),
        parent,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let fiche: FicheEleveDto = serde_json::from_str(&txt).unwrap();
    assert!(fiche.interdictions.is_empty());
    assert!(!txt.contains(motif) && !txt.contains("M. Inconnu A1"));

    // Conflits d'intérêts : tableau pour la direction seule ; déclaration d'une nature inconnue → 400.
    let (st, _) = appel(&app, "GET", "/dossier/conflits-interet", dir, None).await;
    assert_eq!(st, StatusCode::OK);
    for jeton in [cpe, parent] {
        let (st, _) = appel(&app, "GET", "/dossier/conflits-interet", jeton, None).await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/dossier/eleves/{eleve}/conflit-interet"),
        cpe,
        Some(json!({ "nature": "invente" })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Levée : refusée à la vie scolaire, motif obligatoire, puis disparition.
    let lever = format!("/dossier/interdictions/{id}/lever");
    let (st, _) = appel(&app, "POST", &lever, cpe, Some(json!({ "motif": "x" }))).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(&app, "POST", &lever, dir, Some(json!({ "motif": " " }))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(
        &app,
        "POST",
        &lever,
        dir,
        Some(json!({ "motif": "Décision d'appel" })),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, txt) = appel(&app, "GET", &uri, cpe, None).await;
    assert!(
        !txt.contains("Ne pas remettre"),
        "interdiction levée encore visible : {txt}"
    );
}

/// Audit du 2026-12-22 (HTTP) : un parent visé par une interdiction n'ouvre plus l'espace de l'enfant ; le réglage de la
/// direction lui laisse les notes seules, et n'est ni lu ni écrit par un autre profil.
#[tokio::test]
async fn responsable_interdit_http_et_reglage_de_la_direction() {
    let Some(state) = etat().await else {
        eprintln!("skip responsable interdit HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let eleve = cast.eleve_lea_id;
    let (dir, parent) = (
        cast.direction.token.as_str(),
        cast.parent_lea.token.as_str(),
    );
    let resume = format!("/famille/enfants/{eleve}/resume");
    let (st, txt) = appel(&app, "GET", &resume, parent, None).await;
    assert_eq!(st, StatusCode::OK, "témoin : {txt}");

    let (_, txt) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{eleve}/fiche"),
        dir,
        None,
    )
    .await;
    let fiche: FicheEleveDto = serde_json::from_str(&txt).unwrap();
    let personne = fiche
        .responsables
        .iter()
        .find(|r| r.personne.email.as_deref() == Some(cast.parent_lea.email.as_str()))
        .expect("parent")
        .personne
        .id;
    let corps = json!({ "personne_id": personne, "objet": ["remise"], "fondement": "decision_justice", "consigne": "Prévenir" });
    let (st, txt) = appel(
        &app,
        "POST",
        &format!("/dossier/eleves/{eleve}/interdictions"),
        dir,
        Some(corps),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{txt}");
    let (st, _) = appel(&app, "GET", &resume, parent, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND, "fermé par défaut");

    let reglage = "/dossier/responsables-interdits/reglage";
    let ouvrir = json!({ "lit_scolarite": true, "motif": "Droit d'être informé de la scolarité" });
    for jeton in [parent, cast.cpe.token.as_str(), cast.compta.token.as_str()] {
        assert_eq!(
            appel(&app, "GET", reglage, jeton, None).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            appel(&app, "PUT", reglage, jeton, Some(ouvrir.clone()))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
    }
    let (st, _) = appel(
        &app,
        "PUT",
        reglage,
        dir,
        Some(json!({ "lit_scolarite": true })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "motif obligatoire");
    let (st, txt) = appel(&app, "PUT", reglage, dir, Some(ouvrir)).await;
    assert_eq!(st, StatusCode::OK, "{txt}");

    let (st, txt) = appel(&app, "GET", &resume, parent, None).await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let v: serde_json::Value = serde_json::from_str(&txt).unwrap();
    assert_eq!(
        (
            v["absences_a_justifier"].clone(),
            v["carnet_a_signer"].clone()
        ),
        (json!([]), json!([]))
    );
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/dossier/eleves/{eleve}/fiche"),
        parent,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND, "la fiche reste fermée");
}
