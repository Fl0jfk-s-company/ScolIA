//! Pages légales publiques et invitation groupée des comptes en attente (HTTP, base locale, messagerie à blanc).
//!
//! Sans `ENT_DATABASE_URL` : tests ignorés proprement.

#![cfg(feature = "labo")]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const MDP: &str = "DevLocalPass1!";

async fn banc() -> Option<(axum::Router, sqlx::PgPool)> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    ent_db::assert_local_postgres_url(&url).expect("base de test locale uniquement");
    let mut ent = ent_db::PgEnt::connect(&url).await.expect("base");
    ent.migrate().await.expect("migrations");
    ent.install_mail_dry_run();
    let base = sqlx::PgPool::connect(&url).await.expect("base de test");
    Some((ent_api::app(ent_api::AppState::nouveau(ent)), base))
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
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
    let res = app.clone().oneshot(req).await.unwrap();
    let statut = res.status();
    let octets = res.into_body().collect().await.unwrap().to_bytes();
    (statut, serde_json::from_slice(&octets).unwrap_or(json!({})))
}

/// Compte de labo : (jeton, identifiant).
async fn inscrire(app: &axum::Router, etab: Uuid, role: &str) -> (String, Uuid) {
    let email = format!("ecrans-{role}-{}@ent.local", Uuid::new_v4().simple());
    let corps = json!({"email": email, "password": MDP, "etablissement_id": etab, "role": role});
    let (st, _) = appel(app, "POST", "/auth/register", None, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "register {role}");
    let corps = json!({"email": email, "password": MDP, "etablissement_id": etab});
    let (st, b) = appel(app, "POST", "/auth/login", None, Some(corps)).await;
    assert_eq!(st, StatusCode::OK, "login");
    (
        b["token"].as_str().unwrap().to_string(),
        Uuid::parse_str(b["user_id"].as_str().unwrap()).unwrap(),
    )
}

#[tokio::test]
async fn les_mentions_sont_publiques_mais_seule_la_direction_les_regle() {
    let Some((app, _)) = banc().await else { return };
    let etab = Uuid::new_v4();
    let (admin, _) = inscrire(&app, etab, "admin").await;
    let (parent, _) = inscrire(&app, etab, "parent").await;
    let (_, base) = banc().await.expect("base");
    let journal = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'mentions_publiques_modifiees'",
        )
        .bind(etab)
        .fetch_one(&base)
        .await
        .unwrap()
    };
    let public = format!("/public/mentions?etablissement_id={etab}");
    let reglage = "/etablissement/mentions";

    let (st, _) = appel(&app, "GET", &public, None, None).await;
    assert_eq!(st, StatusCode::OK);
    // Ouvrir le réglage ne modifie rien : rien au journal.
    let (st, _) = appel(&app, "GET", reglage, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(journal().await, 0);
    let saisie = json!({"editeur_nom": "Association Test", "siret": "12345678901234", "version_attendue": 0});
    let (st, _) = appel(&app, "PUT", reglage, Some(&parent), Some(saisie.clone())).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, r) = appel(&app, "PUT", reglage, Some(&admin), Some(saisie.clone())).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert!(
        !r["manquants"].as_array().unwrap().is_empty(),
        "l'hébergeur manque encore : {r}"
    );
    // Version périmée : rien n'est écrasé.
    let (st, _) = appel(&app, "PUT", reglage, Some(&admin), Some(saisie)).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (_, p) = appel(&app, "GET", &public, None, None).await;
    assert!(p.to_string().contains("Association Test"), "{p}");
    let (st, _) = appel(&app, "GET", reglage, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(journal().await, 1, "un seul enregistrement réussi");
}

#[tokio::test]
async fn les_invitations_groupees_respectent_les_droits_et_le_delai() {
    let Some((app, base)) = banc().await else {
        return;
    };
    let etab = Uuid::new_v4();
    let (admin, _) = inscrire(&app, etab, "admin").await;
    let (prof, _) = inscrire(&app, etab, "prof").await;
    let (_, parent) = inscrire(&app, etab, "parent").await;
    // Compte jamais activé : marqué comme tel et sans session.
    sqlx::query("UPDATE ent_user SET activation_attendue = true WHERE id = $1")
        .bind(parent)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_session WHERE user_id = $1")
        .bind(parent)
        .execute(&base)
        .await
        .unwrap();

    // Accès suspendu, jamais activé : aucun lien ne doit lui parvenir.
    let (_, suspendu) = inscrire(&app, etab, "parent").await;
    sqlx::query("UPDATE ent_user SET activation_attendue = true WHERE id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_session WHERE user_id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_membership SET etat = 'suspendu' WHERE user_id = $1")
        .bind(suspendu)
        .execute(&base)
        .await
        .unwrap();
    // Élève sans compte : il passe par la lecture de son adresse.
    let corps = json!({"nom": "Sanscompte", "prenom": "Ela", "classe": "3A"});
    let (st, eleve) = appel(&app, "POST", "/eleves", Some(&admin), Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{eleve}");

    let attente = "/comptes/invitations/attente";
    let (st, _) = appel(&app, "GET", attente, Some(&prof), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, a) = appel(&app, "GET", attente, Some(&admin), None).await;
    assert_eq!(st, StatusCode::OK, "{a}");
    let ligne = a["lignes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == Value::String(parent.to_string()))
        .unwrap_or_else(|| panic!("le parent jamais activé doit être listé : {a}"));
    assert_eq!(ligne["etat"], "a_envoyer");
    let listes = a.to_string();
    assert!(
        !listes.contains(&suspendu.to_string()),
        "accès suspendu listé : {a}"
    );
    assert!(
        listes.contains("Sanscompte"),
        "élève sans compte absent : {a}"
    );

    let envoyer = "/comptes/invitations/envoyer";
    let demande = json!({"comptes": [parent], "eleves": []});
    let (st, r) = appel(&app, "POST", envoyer, Some(&admin), Some(demande.clone())).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r[0]["resultat"], "envoyee", "{r}");
    let (_, r) = appel(&app, "POST", envoyer, Some(&admin), Some(demande)).await;
    assert_eq!(
        r[0]["resultat"], "recente",
        "jamais deux envois en 24 h : {r}"
    );
}

/// Élève créé par l'API, avec sa fiche personne et son adresse.
async fn eleve_avec_fiche(
    app: &axum::Router,
    base: &sqlx::PgPool,
    admin: &str,
    etab: Uuid,
    nom: &str,
) -> Uuid {
    let corps = json!({"nom": nom, "prenom": "Ela", "classe": "3A"});
    let (st, eleve) = appel(app, "POST", "/eleves", Some(admin), Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED, "{eleve}");
    let id = Uuid::parse_str(eleve["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE ent_eleve SET status = 'actif' WHERE id = $1 AND etablissement_id = $2")
        .bind(id)
        .bind(etab)
        .execute(base)
        .await
        .unwrap();
    id
}

async fn fiche(base: &sqlx::PgPool, etab: Uuid, nom: &str, email: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, email) VALUES ($1,$2,$3,$4)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(email)
        .execute(base)
        .await
        .unwrap();
    id
}

async fn lien(base: &sqlx::PgPool, etab: Uuid, eleve: Uuid, personne: Uuid, droits: bool) {
    sqlx::query(
        "INSERT INTO ent_eleve_lien
            (id, etablissement_id, eleve_id, personne_id, lien, peut_voir_notes, peut_voir_vs, peut_justifier_absence,
             peut_autoriser_sorties)
         VALUES ($1,$2,$3,$4,'parent',$5,$5,$5,$5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .bind(droits)
    .execute(base)
    .await
    .unwrap();
}

#[tokio::test]
async fn les_responsables_sans_compte_sont_invites_une_seule_fois_par_fratrie() {
    let Some((app, base)) = banc().await else {
        return;
    };
    let etab = Uuid::new_v4();
    let (admin, _) = inscrire(&app, etab, "admin").await;
    let aine = eleve_avec_fiche(&app, &base, &admin, etab, "Aine").await;
    let cadet = eleve_avec_fiche(&app, &base, &admin, etab, "Cadet").await;
    let u = Uuid::new_v4().simple().to_string();
    // Saisie avec des majuscules : le compte doit quand même pouvoir se connecter.
    let mere = fiche(&base, etab, "Mere", &format!("Mere-{u}@Exemple.FR")).await;
    lien(&base, etab, aine, mere, true).await;
    lien(&base, etab, cadet, mere, true).await;
    let sans_droit = fiche(&base, etab, "Voisin", &format!("voisin-{u}@exemple.fr")).await;
    lien(&base, etab, aine, sans_droit, false).await;
    let a = fiche(&base, etab, "DoubleA", &format!("double-{u}@exemple.fr")).await;
    let b = fiche(&base, etab, "DoubleB", &format!("double-{u}@exemple.fr")).await;
    lien(&base, etab, aine, a, true).await;
    lien(&base, etab, cadet, b, true).await;

    // La fiche de l'élève porte l'adresse d'un responsable : jamais d'invitation de l'enfant à cette adresse.
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, email, eleve_id) VALUES ($1,$2,'Aine',$3,$4)
         ON CONFLICT (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL DO UPDATE SET email = EXCLUDED.email",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(format!("parent-aine-{u}@exemple.fr"))
    .bind(aine)
    .execute(&base)
    .await
    .unwrap();
    let pere = fiche(&base, etab, "Pere", &format!("parent-aine-{u}@exemple.fr")).await;
    lien(&base, etab, aine, pere, true).await;

    // Parent sous ordonnance de protection : ni proposé, ni invité.
    let ecarte = fiche(&base, etab, "Ecarte", &format!("ecarte-{u}@exemple.fr")).await;
    lien(&base, etab, aine, ecarte, true).await;
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction
            (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4,ARRAY['communication'],'ordonnance_protection','Ne rien transmettre',ent_aujourdhui() - 1,$5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(aine)
    .bind(ecarte)
    .bind(Uuid::new_v4())
    .execute(&base)
    .await
    .unwrap();

    let (st, apercu) = appel(
        &app,
        "GET",
        "/comptes/invitations/attente",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{apercu}");
    assert!(
        !apercu.to_string().contains(&ecarte.to_string()),
        "parent sous interdiction proposé : {apercu}"
    );
    let lignes = apercu["lignes"].as_array().unwrap();
    let de = |id: Uuid| {
        lignes
            .iter()
            .filter(|l| l["id"] == Value::String(id.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        de(mere).len(),
        1,
        "une seule ligne pour deux enfants : {apercu}"
    );
    assert_eq!(de(mere)[0]["etat"], "a_envoyer");
    assert!(de(sans_droit).is_empty(), "lien sans droit : {apercu}");
    assert_eq!(de(a)[0]["etat"], "adresse_partagee");
    assert_eq!(de(aine)[0]["etat"], "adresse_responsable", "{apercu}");

    let demande = json!({"eleves": [aine], "responsables": [mere, b, sans_droit, ecarte]});
    let (st, r) = appel(
        &app,
        "POST",
        "/comptes/invitations/envoyer",
        Some(&admin),
        Some(demande),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let resultats: Vec<&str> = r
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["resultat"].as_str().unwrap())
        .collect();
    assert_eq!(
        resultats,
        [
            "adresse_responsable",
            "envoyee",
            "adresse_partagee",
            "refusee",
            "refusee"
        ],
        "{r}"
    );
    let liens: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT user_id) FROM ent_eleve_lien WHERE etablissement_id = $1 AND personne_id = $2 AND user_id IS NOT NULL",
    )
    .bind(etab)
    .bind(mere)
    .fetch_one(&base)
    .await
    .unwrap();
    assert_eq!(liens, 1, "un seul compte pour la fratrie");
    let envois: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_password_reset r JOIN ent_membership m ON m.user_id = r.user_id
          WHERE m.etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(&base)
    .await
    .unwrap();
    assert_eq!(envois, 1, "seul le responsable en règle a reçu un lien");
    let mdp_hache = ent_auth::hash_password(MDP).unwrap();
    sqlx::query(
        "UPDATE ent_user SET password_hash = $2
          WHERE id = (SELECT user_id FROM ent_personne WHERE id = $1)",
    )
    .bind(mere)
    .bind(mdp_hache)
    .execute(&base)
    .await
    .unwrap();
    let connexion =
        json!({"email": format!("Mere-{u}@Exemple.FR"), "password": MDP, "etablissement_id": etab});
    let (st, b) = appel(&app, "POST", "/auth/login", None, Some(connexion)).await;
    assert_eq!(
        st,
        StatusCode::OK,
        "le responsable doit pouvoir se connecter : {b}"
    );

    let demande = json!({"responsables": [mere]});
    let (_, r) = appel(
        &app,
        "POST",
        "/comptes/invitations/envoyer",
        Some(&admin),
        Some(demande),
    )
    .await;
    assert_eq!(r[0]["resultat"], "refusee", "déjà un compte : {r}");
}

/// Dernier jeton de réinitialisation envoyé à cette adresse, lu dans le courriel à blanc.
async fn jeton_recu(
    courriels: &(impl Fn() -> Vec<(String, String, String)> + Sync),
    email: &str,
    deja: usize,
) -> String {
    for _ in 0..100 {
        let recus: Vec<String> = courriels()
            .into_iter()
            .filter(|(a, _, _)| a == email)
            .map(|(_, _, corps)| corps)
            .collect();
        if recus.len() > deja {
            let corps = recus.last().unwrap();
            let lien = corps
                .split_whitespace()
                .find(|m| m.contains("/reset-mot-de-passe?token="))
                .unwrap_or_else(|| panic!("lien absent : {corps}"));
            return lien.split("token=").nth(1).unwrap().to_string();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("aucun courriel reçu par {email}");
}

#[tokio::test]
async fn le_lien_de_choix_du_mot_de_passe_sert_une_fois_et_expire() {
    let Some(url) = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        return;
    };
    ent_db::assert_local_postgres_url(&url).expect("base de test locale uniquement");
    let mut ent = ent_db::PgEnt::connect(&url).await.expect("base");
    ent.migrate().await.expect("migrations");
    ent.install_mail_dry_run();
    let mailer = ent.mailer().clone();
    let courriels = move || mailer.dry_run_corps();
    let base = sqlx::PgPool::connect(&url).await.expect("base de test");
    let app = ent_api::app(ent_api::AppState::nouveau(ent));

    let etab = Uuid::new_v4();
    let email = format!("lien-{}@ent.local", Uuid::new_v4().simple());
    let corps =
        json!({"email": email, "password": MDP, "etablissement_id": etab, "role": "parent"});
    let (st, _) = appel(&app, "POST", "/auth/register", None, Some(corps)).await;
    assert_eq!(st, StatusCode::CREATED);
    let demander = || {
        appel(
            &app,
            "POST",
            "/auth/forgot-password",
            None,
            Some(json!({"email": email})),
        )
    };
    let choisir = |jeton: String, mdp: &'static str| {
        appel(
            &app,
            "POST",
            "/auth/reset-password",
            None,
            Some(json!({"token": jeton, "new_password": mdp})),
        )
    };
    let connecter = |mdp: &'static str| {
        appel(
            &app,
            "POST",
            "/auth/login",
            None,
            Some(json!({"email": email, "password": mdp, "etablissement_id": etab})),
        )
    };

    let (st, _) = demander().await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let jeton = jeton_recu(&courriels, &email, 0).await;

    // Mot de passe trop faible : refusé, le lien reste utilisable.
    let (st, _) = choisir(jeton.clone(), "court").await;
    assert!(st.is_client_error(), "{st}");
    let (st, r) = choisir(jeton.clone(), "NouveauPass2027!").await;
    assert_eq!(st, StatusCode::NO_CONTENT, "{r}");
    let (st, _) = connecter("NouveauPass2027!").await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = connecter(MDP).await;
    assert_ne!(st, StatusCode::OK, "l'ancien mot de passe ne marche plus");

    // Déjà utilisé.
    let (st, _) = choisir(jeton, "AutrePass2027!x").await;
    assert!(st.is_client_error(), "{st}");

    // Expiré.
    let (st, _) = demander().await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let jeton = jeton_recu(&courriels, &email, 1).await;
    sqlx::query(
        "UPDATE ent_password_reset SET expires_at = now() - interval '1 minute'
          WHERE used_at IS NULL AND user_id = (SELECT id FROM ent_user WHERE email = $1)",
    )
    .bind(&email)
    .execute(&base)
    .await
    .unwrap();
    let (st, _) = choisir(jeton, "AutrePass2027!x").await;
    assert!(st.is_client_error(), "{st}");
    let (st, _) = connecter("NouveauPass2027!").await;
    assert_eq!(st, StatusCode::OK, "le lien expiré n'a rien changé");
}
