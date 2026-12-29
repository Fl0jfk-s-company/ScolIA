//! Socle 27, G1, G2, G9 (HTTP) : registre des traitements, durées et analyse d'impact, du premier affichage à la
//! validation. Session exigée, droits de chaque geste, et réponses lisibles par les types du client web.
//!
//! Base locale de labo (cast Harry Potter).

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ent_auth::{Action, Portee};
use ent_db::{Droit, RoleSaisie};
use ent_types::rgpd_conformite::*;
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
) -> (StatusCode, Vec<u8>) {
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
    (
        st,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

async fn ok<T: serde::de::DeserializeOwned>(
    app: &axum::Router,
    m: &str,
    uri: &str,
    jeton: &str,
    corps: Option<Value>,
) -> T {
    let (st, o) = appel(app, m, uri, Some(jeton), corps).await;
    assert!(
        st.is_success(),
        "{m} {uri} : {st} {}",
        String::from_utf8_lossy(&o)
    );
    serde_json::from_slice(&o)
        .unwrap_or_else(|e| panic!("{m} {uri} : {e} dans {}", String::from_utf8_lossy(&o)))
}

#[tokio::test]
async fn conformite_http_du_premier_affichage_a_la_validation() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip conformité HTTP: ENT_DATABASE_URL");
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

    let fiche = json!({"finalite": null, "base_legale": "mission_interet_public", "motif": null, "responsable": "etablissement", "responsable_libelle": null});
    let gestes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/rgpd/conformite".into(), None),
        (
            "POST",
            "/rgpd/conformite/documents/procedure_droits".into(),
            Some(json!({"etat": "valide", "raison": null})),
        ),
        (
            "PUT",
            "/rgpd/conformite/statut".into(),
            Some(json!({"profil": "public"})),
        ),
        ("GET", "/rgpd/registre".into(), None),
        ("GET", "/rgpd/registre/registre.pdf".into(), None),
        ("GET", "/rgpd/registre/historique".into(), None),
        ("POST", "/rgpd/registre/propositions".into(), None),
        ("POST", "/rgpd/registre/validation".into(), None),
        (
            "POST",
            "/rgpd/registre/hors-scolia".into(),
            Some(json!({"libelle": "Essai", "finalite": "Essai"})),
        ),
        (
            "DELETE",
            "/rgpd/registre/hors-scolia/local_essai".into(),
            None,
        ),
        (
            "POST",
            "/rgpd/registre/fiches/documents".into(),
            Some(fiche.clone()),
        ),
        (
            "POST",
            "/rgpd/registre/fiches/documents/destinataires".into(),
            Some(json!({"libelle": "Rectorat", "nature": "administration"})),
        ),
        (
            "POST",
            "/rgpd/registre/fiches/documents/destinataires/retrait".into(),
            Some(json!({"libelle": "Rectorat"})),
        ),
        ("GET", "/rgpd/sous-traitants".into(), None),
        (
            "POST",
            "/rgpd/sous-traitants".into(),
            Some(
                json!({"nom": "Photographe", "service": "Photos", "region": null, "accord_connu": true}),
            ),
        ),
        (
            "POST",
            "/rgpd/sous-traitants/retrait".into(),
            Some(json!({"nom": "Photographe", "service": "Photos"})),
        ),
        (
            "POST",
            format!("/rgpd/sous-traitants/annonces/{}/objection", Uuid::new_v4()),
            Some(json!({"motif": "essai"})),
        ),
        ("GET", "/rgpd/durees".into(), None),
        ("POST", "/rgpd/durees/chargement".into(), None),
        (
            "POST",
            "/rgpd/durees/acc.trace".into(),
            Some(json!({"utilite_mois": 12, "intermediaire_mois": null, "motif": "Choix local"})),
        ),
        (
            "POST",
            "/rgpd/durees/validation".into(),
            Some(json!({"durees": [{"code": "acc.trace", "version": 1}]})),
        ),
        ("GET", "/rgpd/analyse-impact".into(), None),
        (
            "POST",
            "/rgpd/analyse-impact/reponses".into(),
            Some(json!({"code": "biometrie", "valeur": {"type": "code", "valeur": "non"}})),
        ),
        (
            "POST",
            "/rgpd/analyse-impact/redaction".into(),
            Some(json!({"mesures_locales": null})),
        ),
        (
            "POST",
            "/rgpd/analyse-impact/traitements".into(),
            Some(json!({"code": "documents", "lier": true})),
        ),
        ("POST", "/rgpd/analyse-impact/validation".into(), None),
        ("GET", "/rgpd/mentions".into(), None),
        ("POST", "/rgpd/mentions/familles/publication".into(), None),
        ("GET", "/rgpd/pourquoi/acc.trace".into(), None),
        ("GET", "/rgpd/revue-annuelle".into(), None),
        (
            "POST",
            "/rgpd/revue-annuelle".into(),
            Some(json!({"points": [], "observations": null})),
        ),
        ("GET", "/rgpd/rapport-annuel".into(), None),
    ];
    for (m, uri, corps) in &gestes {
        let (st, _) = appel(&app, m, uri, None, corps.clone()).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "sans session : {m} {uri}");
        for jeton in [prof, parent] {
            let (st, o) = appel(&app, m, uri, Some(jeton), corps.clone()).await;
            assert_eq!(
                st,
                StatusCode::FORBIDDEN,
                "{m} {uri} : {}",
                String::from_utf8_lossy(&o)
            );
        }
    }

    // Registre : prérempli, gardé d'un geste, validé.
    let r: RegistreDto = ok(&app, "GET", "/rgpd/registre", dir, None).await;
    assert!(
        !r.fiches.is_empty()
            && r.fiches
                .iter()
                .all(|f| !f.finalite.is_empty() && !f.base_legale.is_empty())
    );
    let _: RegistreDto = ok(
        &app,
        "POST",
        "/rgpd/registre/fiches/documents",
        dir,
        Some(fiche),
    )
    .await;
    let _: RegistreDto = ok(&app, "POST", "/rgpd/registre/propositions", dir, None).await;
    let r: RegistreDto = ok(&app, "POST", "/rgpd/registre/validation", dir, None).await;
    assert!(r
        .fiches
        .iter()
        .filter(|f| f.actif)
        .all(|f| f.etat == "valide" && f.version_validee.is_some()));
    // La lecture relève seule ce qui a changé.
    let d = json!({"libelle": "Rectorat", "nature": "administration"});
    let r: RegistreDto = ok(
        &app,
        "POST",
        "/rgpd/registre/fiches/documents/destinataires",
        dir,
        Some(d),
    )
    .await;
    let f = r.fiches.iter().find(|f| f.code == "documents").unwrap();
    assert_eq!(
        (f.etat.as_str(), f.ecarts_ouverts.as_slice()),
        ("a_revoir", &["destinataire_ajoute".to_string()][..])
    );
    let (st, pdf) = appel(&app, "GET", "/rgpd/registre/registre.pdf", Some(dir), None).await;
    assert!(st == StatusCode::OK && pdf.starts_with(b"%PDF"));

    // Durées : la direction propose, elle ne valide pas (le DPO ou le rôle désigné).
    let a = json!({"utilite_mois": 12, "intermediaire_mois": null, "motif": "Choix local"});
    let p: PolitiqueConservationDto =
        ok(&app, "POST", "/rgpd/durees/acc.trace", dir, Some(a)).await;
    let t = p
        .regles
        .iter()
        .find(|r| r.categorie == "acc.trace")
        .unwrap();
    assert_eq!((t.utilite_mois, t.bornes.utilite_max), (Some(12), Some(36)));
    let hors = json!({"utilite_mois": 60, "intermediaire_mois": null, "motif": "Trop long"});
    let (st, _) = appel(
        &app,
        "POST",
        "/rgpd/durees/acc.trace",
        Some(dir),
        Some(hors),
    )
    .await;
    assert!(st.is_client_error());
    let (st, _) = appel(
        &app,
        "POST",
        "/rgpd/durees/validation",
        Some(dir),
        Some(json!({"durees": [{"code": "acc.trace", "version": 1}]})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let p: PolitiqueConservationDto = ok(
        &app,
        "PUT",
        "/rgpd/conformite/statut",
        dir,
        Some(json!({"profil": "public"})),
    )
    .await;
    assert_eq!(p.profil, "public");

    // Analyse d'impact : questionnaire, rédaction, validation.
    let mut a: AnalyseImpactDto = ok(&app, "GET", "/rgpd/analyse-impact", dir, None).await;
    let questions = a.questionnaire.questions.clone();
    for q in questions
        .iter()
        .filter(|q| q.statut == "a_repondre" && q.type_question == "oui_non")
    {
        let b = json!({"code": q.code, "valeur": {"type": "code", "valeur": "non"}});
        a = ok(&app, "POST", "/rgpd/analyse-impact/reponses", dir, Some(b)).await;
    }
    assert!(
        a.analyse.a_declarer.is_empty() && a.questionnaire.nb_a_repondre == 0,
        "{:?}",
        a.questionnaire
    );
    let b = json!({"mesures_locales": "Armoires fermées à clé."});
    let a: AnalyseImpactDto =
        ok(&app, "POST", "/rgpd/analyse-impact/redaction", dir, Some(b)).await;
    assert_eq!(
        a.analyse.brouillon.unwrap().mesures_locales.as_deref(),
        Some("Armoires fermées à clé.")
    );
    let a: AnalyseImpactDto = ok(
        &app,
        "POST",
        "/rgpd/analyse-impact/redaction",
        dir,
        Some(json!({"mesures_locales": ""})),
    )
    .await;
    assert_eq!(
        a.analyse.brouillon.unwrap().mesures_locales,
        None,
        "un texte vide efface"
    );
    let a: AnalyseImpactDto = ok(&app, "POST", "/rgpd/analyse-impact/validation", dir, None).await;
    assert!(a.analyse.brouillon.is_none() && a.analyse.en_vigueur.unwrap().a_jour);

    let m: Vec<MentionDto> = ok(&app, "GET", "/rgpd/mentions", dir, None).await;
    assert!(m
        .iter()
        .any(|m| m.public == "familles" && !m.sections.is_empty()));
    let s: SousTraitantsDto = ok(&app, "GET", "/rgpd/sous-traitants", dir, None).await;
    assert!(s.locaux.is_empty());
    let c: TableauConformiteDto = ok(&app, "GET", "/rgpd/conformite", dir, None).await;
    assert!(c
        .documents
        .iter()
        .any(|d| d.code == "aipd" && d.etat == "valide"));
}

/// Un rôle qui peut écrire sans pouvoir lire la page est refusé avant l'écriture : jamais un refus après coup.
#[tokio::test]
async fn sans_droit_de_lecture_rien_n_est_ecrit() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip conformité HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state.clone());
    let (etab, admin) = (cast.etablissement_id, cast.admin.user_id);
    let role = state
        .ent
        .creer_role_for_actor(
            etab,
            admin,
            "admin",
            RoleSaisie {
                nom: format!("Écriture seule {}", Uuid::new_v4()),
                description: None,
                modele: None,
                droits: vec![Droit {
                    action: Action::ConformiteGerer,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                }],
            },
        )
        .await
        .expect("rôle");
    let compte = cast.administratif.user_id;
    state
        .ent
        .attribuer_role_for_actor(etab, admin, "admin", role.id, compte, None)
        .await
        .expect("attribution");
    let jeton = cast.administratif.token.as_str();
    for (m, uri, corps) in [
        (
            "PUT",
            "/rgpd/conformite/statut",
            json!({"profil": "public"}),
        ),
        (
            "POST",
            "/rgpd/registre/hors-scolia",
            json!({"libelle": "Cahier", "finalite": "Accueil"}),
        ),
        (
            "POST",
            "/rgpd/sous-traitants",
            json!({"nom": "Photographe", "service": "Photos", "region": null, "accord_connu": true}),
        ),
    ] {
        let (st, _) = appel(&app, m, uri, Some(jeton), Some(corps)).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m} {uri}");
    }
    let dir = cast.direction.token.as_str();
    let h: Vec<ChangementRegistreDto> =
        ok(&app, "GET", "/rgpd/registre/historique", dir, None).await;
    assert!(h.is_empty(), "{h:?}");
}

/// « Vos données » est ouverte à tout compte connecté ; la revue annuelle s'enregistre une fois, puis le rapport le dit.
#[tokio::test]
async fn vos_donnees_revue_et_rapport_annuels_http() {
    let Some(url) = super::tests_l3::url_locale() else {
        eprintln!("skip conformité HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state.clone());
    let (dir, parent) = (
        cast.direction.token.as_str(),
        cast.parent_lea.token.as_str(),
    );

    let (st, _) = appel(&app, "GET", "/rgpd/vos-donnees", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let v: VosDonneesDto = ok(&app, "GET", "/rgpd/vos-donnees", parent, None).await;
    assert!(!v.rubriques.is_empty() && !v.droits.is_empty());

    let p: PourquoiDto = ok(&app, "GET", "/rgpd/pourquoi/acc.trace", dir, None).await;
    assert!(!p.texte.is_empty());

    let r: RevueAnnuelleDto = ok(&app, "GET", "/rgpd/revue-annuelle", dir, None).await;
    assert_eq!(r.faits.len(), 4);
    let points: Vec<Value> = r
        .faits
        .iter()
        .map(|f| json!({"code": f.code, "constat": "revu_sans_suite", "commentaire": null}))
        .collect();
    // La base de labo est partagée : la revue de l'année a pu être enregistrée par un passage précédent.
    if r.faite.is_none() {
        let apres: RevueAnnuelleDto = ok(
            &app,
            "POST",
            "/rgpd/revue-annuelle",
            dir,
            Some(json!({"points": points, "observations": "Rien à signaler"})),
        )
        .await;
        assert!(apres.faite.is_some());
    }
    let (st, _) = appel(
        &app,
        "POST",
        "/rgpd/revue-annuelle",
        Some(dir),
        Some(json!({"points": points, "observations": null})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "une seule revue par année");
    let rapport: RapportAnnuelDto = ok(&app, "GET", "/rgpd/rapport-annuel", dir, None).await;
    assert!(rapport.revue_faite && !rapport.texte.is_empty());
}
