//! Socle 11, lot MB4b : appareils mobiles (`/mobile/appareils`), en HTTP sur la base locale. L'horloge est injectée.

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use chrono::{Duration, TimeZone, Utc};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use tower::ServiceExt;
use uuid::Uuid;

const MDP: &str = "DevLocalPass1!";
const APPLI: (&str, &str) = ("x-scolia-appli", "android/1.4.2 (build 142)");

struct Banc {
    app: axum::Router,
    etab: Uuid,
    decalage: Arc<AtomicI64>,
}

async fn banc() -> Option<Banc> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let mut state = AppState::nouveau(ent);
    let decalage = Arc::new(AtomicI64::new(0));
    let d = decalage.clone();
    let base = Utc.with_ymd_and_hms(2027, 3, 8, 10, 0, 0).unwrap();
    state.horloge = Arc::new(move || base + Duration::seconds(d.load(Ordering::SeqCst)));
    Some(Banc {
        app: app(state),
        etab: Uuid::new_v4(),
        decalage,
    })
}

fn maintenant_s() -> i64 {
    Utc.with_ymd_and_hms(2027, 3, 8, 10, 0, 0)
        .unwrap()
        .timestamp()
}

struct Appareil {
    paire: EcdsaKeyPair,
    rng: SystemRandom,
}

fn appareil() -> Appareil {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
    let paire =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    Appareil { paire, rng }
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

impl Appareil {
    fn cle(&self) -> String {
        b64().encode(self.paire.public_key().as_ref())
    }
    fn en_tete(&self, corps: &[u8], idem: &str, t: i64) -> String {
        let m = crate::mobile_signature::message_signe(
            "POST",
            "/mobile/appareils",
            corps,
            Some(idem),
            t,
            false,
        );
        let s = self.paire.sign(&self.rng, &m).unwrap();
        format!("v1; t={t}; p=0; s={}", b64().encode(s.as_ref()))
    }
}

struct Reponse {
    statut: StatusCode,
    texte: String,
}

impl Reponse {
    fn json(&self) -> Value {
        serde_json::from_str(&self.texte)
            .unwrap_or_else(|_| panic!("corps non JSON : {}", self.texte))
    }
    fn code(&self) -> String {
        self.json()["erreur"]["code"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }
}

async fn envoyer(
    b: &Banc,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    en_tetes: &[(&str, &str)],
    corps: Option<Vec<u8>>,
) -> Reponse {
    let mut r = Request::builder().method(methode).uri(uri);
    if let Some(j) = jeton {
        r = r.header("authorization", format!("Bearer {j}"));
    }
    for (k, v) in en_tetes {
        r = r.header(*k, *v);
    }
    let corps = match corps {
        Some(c) => {
            r = r.header("content-type", "application/json");
            Body::from(c)
        }
        None => Body::empty(),
    };
    let res = b.app.clone().oneshot(r.body(corps).unwrap()).await.unwrap();
    let (parts, body) = res.into_parts();
    let octets = axum::body::to_bytes(body, 1 << 20).await.unwrap();
    Reponse {
        statut: parts.status,
        texte: String::from_utf8_lossy(&octets).to_string(),
    }
}

async fn inscrire(b: &Banc) -> String {
    let email = format!("mb4b-{}@ent.local", Uuid::new_v4().simple());
    let r = envoyer(
        b,
        "POST",
        "/auth/register",
        None,
        &[],
        Some(serde_json::to_vec(&json!({"email": email, "password": MDP, "etablissement_id": b.etab, "role": "administratif"})).unwrap()),
    )
    .await;
    assert_eq!(r.statut, StatusCode::CREATED, "register : {}", r.texte);
    email
}

async fn connecter(b: &Banc, email: &str, client: &str) -> String {
    let r = envoyer(
        b,
        "POST",
        "/auth/login",
        None,
        &[],
        Some(serde_json::to_vec(&json!({"email": email, "password": MDP, "etablissement_id": b.etab, "client": client})).unwrap()),
    )
    .await;
    assert_eq!(r.statut, StatusCode::OK, "login : {}", r.texte);
    r.json()["token"].as_str().unwrap().to_string()
}

/// Enrôle `a` avec une signature valide (instant `t`), clé d'idempotence fraîche.
async fn enroler(b: &Banc, jeton: &str, a: &Appareil, nom: &str, t: i64) -> Reponse {
    let corps =
        serde_json::to_vec(&json!({"nom": nom, "plateforme": "android", "cle_publique": a.cle()}))
            .unwrap();
    let idem = Uuid::new_v4().to_string();
    let sig = a.en_tete(&corps, &idem, t);
    envoyer(
        b,
        "POST",
        "/mobile/appareils",
        Some(jeton),
        &[
            APPLI,
            ("idempotency-key", &idem),
            ("x-scolia-signature", &sig),
        ],
        Some(corps),
    )
    .await
}

async fn lister(b: &Banc, jeton: &str) -> Vec<Value> {
    let r = envoyer(b, "GET", "/mobile/appareils", Some(jeton), &[APPLI], None).await;
    assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
    r.json().as_array().unwrap().clone()
}

#[tokio::test]
async fn mb4b_enrolement_liste_et_revocation() {
    let Some(b) = banc().await else {
        return eprintln!("skip MB4b : ENT_DATABASE_URL");
    };
    let email = inscrire(&b).await;
    let jeton = connecter(&b, &email, "mobile").await;
    let a = appareil();
    let r = enroler(&b, &jeton, &a, "Téléphone de Léa", maintenant_s()).await;
    assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
    let id = r.json()["id"].as_str().unwrap().to_string();
    assert!(
        r.json().get("cle_publique").is_none(),
        "la clé ne ressort pas"
    );

    let liste = lister(&b, &jeton).await;
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0]["id"], id.as_str());
    assert_eq!(liste[0]["courant"], true);
    assert!(liste[0]["revoque_le"].is_null());

    // Une autre session de la même personne voit l'appareil, non courant.
    let autre = connecter(&b, &email, "mobile").await;
    let l2 = lister(&b, &autre).await;
    assert_eq!(l2[0]["courant"], false);

    // Révocation par l'autre session : l'appareil et la session qui l'a enrôlé tombent.
    let r = envoyer(
        &b,
        "DELETE",
        &format!("/mobile/appareils/{id}"),
        Some(&autre),
        &[APPLI, ("idempotency-key", &Uuid::new_v4().to_string())],
        None,
    )
    .await;
    assert_eq!(r.statut, StatusCode::NO_CONTENT);
    let r = envoyer(&b, "GET", "/mobile/appareils", Some(&jeton), &[APPLI], None).await;
    assert_eq!(
        r.statut,
        StatusCode::UNAUTHORIZED,
        "session de l'appareil révoquée"
    );
    let l3 = lister(&b, &autre).await;
    assert_eq!(l3[0]["revoque_motif"], "personne");
    assert!(!l3[0]["revoque_le"].is_null());
    // Déjà révoqué : même 404 que pour un appareil inconnu.
    let r = envoyer(
        &b,
        "DELETE",
        &format!("/mobile/appareils/{id}"),
        Some(&autre),
        &[APPLI, ("idempotency-key", &Uuid::new_v4().to_string())],
        None,
    )
    .await;
    assert_eq!(
        (r.statut, r.code().as_str()),
        (StatusCode::NOT_FOUND, "objet.introuvable")
    );
}

#[tokio::test]
async fn mb4b_preuve_de_possession_exigee() {
    let Some(b) = banc().await else {
        return eprintln!("skip MB4b : ENT_DATABASE_URL");
    };
    let email = inscrire(&b).await;
    let jeton = connecter(&b, &email, "mobile").await;
    let (a, autre) = (appareil(), appareil());
    let corps =
        serde_json::to_vec(&json!({"nom": "Tel", "plateforme": "ios", "cle_publique": a.cle()}))
            .unwrap();
    let idem = Uuid::new_v4().to_string();
    let t = maintenant_s();

    // Pas de signature.
    let r = envoyer(
        &b,
        "POST",
        "/mobile/appareils",
        Some(&jeton),
        &[APPLI, ("idempotency-key", &idem)],
        Some(corps.clone()),
    )
    .await;
    assert_eq!(
        (r.statut, r.code().as_str()),
        (StatusCode::FORBIDDEN, "appareil.non_lie")
    );
    // Signée par une autre clé que celle présentée.
    let sig = autre.en_tete(&corps, &idem, t);
    let r = envoyer(
        &b,
        "POST",
        "/mobile/appareils",
        Some(&jeton),
        &[
            APPLI,
            ("idempotency-key", &idem),
            ("x-scolia-signature", &sig),
        ],
        Some(corps.clone()),
    )
    .await;
    assert_eq!(r.code(), "appareil.non_lie");
    // Instant trop ancien.
    let r = enroler(&b, &jeton, &a, "Tel", t - 600).await;
    assert_eq!(r.code(), "appareil.non_lie");
    // Corps modifié après signature.
    let sig = a.en_tete(&corps, &idem, t);
    let autre_corps =
        serde_json::to_vec(&json!({"nom": "Autre", "plateforme": "ios", "cle_publique": a.cle()}))
            .unwrap();
    let r = envoyer(
        &b,
        "POST",
        "/mobile/appareils",
        Some(&jeton),
        &[
            APPLI,
            ("idempotency-key", &idem),
            ("x-scolia-signature", &sig),
        ],
        Some(autre_corps),
    )
    .await;
    assert_eq!(r.code(), "appareil.non_lie");
    assert!(
        lister(&b, &jeton).await.is_empty(),
        "aucun appareil enrôlé par les refus"
    );
}

#[tokio::test]
async fn mb4b_refus_de_saisie_et_cle_deja_prise() {
    let Some(b) = banc().await else {
        return eprintln!("skip MB4b : ENT_DATABASE_URL");
    };
    let email = inscrire(&b).await;
    let mobile = connecter(&b, &email, "mobile").await;
    let a = appareil();
    let t = maintenant_s();

    // Plateforme et nom invalides.
    let corps =
        serde_json::to_vec(&json!({"nom": "  ", "plateforme": "android", "cle_publique": a.cle()}))
            .unwrap();
    let idem = Uuid::new_v4().to_string();
    let sig = a.en_tete(&corps, &idem, t);
    let r = envoyer(
        &b,
        "POST",
        "/mobile/appareils",
        Some(&mobile),
        &[
            APPLI,
            ("idempotency-key", &idem),
            ("x-scolia-signature", &sig),
        ],
        Some(corps),
    )
    .await;
    assert_eq!(r.code(), "champ.invalide");
    let corps = serde_json::to_vec(
        &json!({"nom": "Tel", "plateforme": "windows", "cle_publique": a.cle()}),
    )
    .unwrap();
    let r = envoyer(
        &b,
        "POST",
        "/mobile/appareils",
        Some(&mobile),
        &[
            APPLI,
            ("idempotency-key", &idem),
            ("x-scolia-signature", &sig),
        ],
        Some(corps),
    )
    .await;
    assert_eq!(r.code(), "champ.invalide");

    // MB4c : le même appareil (même clé) de la même personne, avec une nouvelle session : la clé suit la session
    // (un seul appareil actif, pas de doublon). Une clé active d'une **autre** personne reste un conflit sans fuite.
    assert_eq!(
        enroler(&b, &mobile, &a, "Tel", t).await.statut,
        StatusCode::CREATED
    );
    let seconde = connecter(&b, &email, "mobile").await;
    let r = enroler(&b, &seconde, &a, "Tel (nouvelle session)", t).await;
    assert_eq!(r.statut, StatusCode::CREATED);
    let liste = lister(&b, &seconde).await;
    assert_eq!(liste.len(), 1, "pas de doublon : {liste:?}");
    assert_eq!(liste[0]["courant"], true);
    let email_autre = inscrire(&b).await;
    let jeton_autre = connecter(&b, &email_autre, "mobile").await;
    let r = enroler(&b, &jeton_autre, &a, "Copie", t).await;
    assert_eq!(
        (r.statut, r.code().as_str()),
        (StatusCode::CONFLICT, "objet.conflit")
    );
    let mobile = seconde;

    // Un autre compte ne voit ni ne révoque cet appareil.
    let email2 = inscrire(&b).await;
    let jeton2 = connecter(&b, &email2, "mobile").await;
    assert!(lister(&b, &jeton2).await.is_empty());
    let id = lister(&b, &mobile).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = envoyer(
        &b,
        "DELETE",
        &format!("/mobile/appareils/{id}"),
        Some(&jeton2),
        &[APPLI, ("idempotency-key", &Uuid::new_v4().to_string())],
        None,
    )
    .await;
    assert_eq!(r.statut, StatusCode::NOT_FOUND);
    assert_eq!(lister(&b, &mobile).await.len(), 1, "l'appareil est intact");
    let _ = b.decalage.load(Ordering::SeqCst);
}

#[tokio::test]
async fn mb4b_une_session_un_appareil_et_plafond() {
    let Some(b) = banc().await else {
        return eprintln!("skip MB4b : ENT_DATABASE_URL");
    };
    let email = inscrire(&b).await;
    let jeton = connecter(&b, &email, "mobile").await;
    let t = maintenant_s();
    // Réenrôler depuis la même session remplace l'appareil précédent.
    assert_eq!(
        enroler(&b, &jeton, &appareil(), "Ancien", t).await.statut,
        StatusCode::CREATED
    );
    assert_eq!(
        enroler(&b, &jeton, &appareil(), "Nouveau", t).await.statut,
        StatusCode::CREATED
    );
    let l = lister(&b, &jeton).await;
    assert_eq!(l.len(), 2);
    assert_eq!(l[0]["nom"], "Nouveau");
    assert_eq!(l[1]["revoque_motif"], "remplace");

    // Plafond : 10 appareils actifs au plus, un par session.
    for i in 0..9 {
        let s = connecter(&b, &email, "mobile").await;
        let r = enroler(&b, &s, &appareil(), &format!("Tel {i}"), t).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
    }
    let s = connecter(&b, &email, "mobile").await;
    let r = enroler(&b, &s, &appareil(), "Onzième", t).await;
    assert_eq!(
        (r.statut, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "regle.non_respectee")
    );
}

/// Audit 2026-12-22, PA-01 (règle de production, `strict`) : un jeton volé ne lie pas la clé du voleur.
#[tokio::test]
async fn mb4c_strict_un_jeton_vole_ne_remplace_pas_la_cle() {
    use ent_db::mobile_appareil::ErreurAppareil;
    let Some(url) = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        return eprintln!("skip MB4c : ENT_DATABASE_URL");
    };
    let b = banc().await.expect("banc");
    let ent = Arc::new(PgEnt::connect(&url).await.expect("connect"));
    let email = inscrire(&b).await;
    let jeton = connecter(&b, &email, "mobile").await;
    let moi = envoyer(&b, "GET", "/auth/me", Some(&jeton), &[APPLI], None)
        .await
        .json();
    let user: Uuid = moi["user_id"].as_str().unwrap().parse().unwrap();
    let info = ent
        .resolve_session(&format!("Bearer {jeton}"))
        .await
        .expect("session");
    let (etab, session) = (info.etablissement_id, info.session_id);
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let assurance = |a: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE ent_session SET assurance = $2 WHERE id = $1")
                .bind(session)
                .bind(a)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    let (victime, voleur) = (appareil().cle(), appareil().cle());
    let enroler = |cle: String, quand: chrono::DateTime<Utc>| {
        let ent = ent.clone();
        async move {
            ent.mob_appareil_enroler(etab, user, session, "Tel", "android", &cle, quand, true)
                .await
        }
    };

    // Session ouverte par mot de passe : aucune clé nouvelle.
    assert!(matches!(
        enroler(victime.clone(), Utc::now()).await,
        Err(ErreurAppareil::PreuveInsuffisante)
    ));
    // Passkey, mais trop ancienne.
    assurance("passkey").await;
    assert!(matches!(
        enroler(victime.clone(), Utc::now() + Duration::minutes(16)).await,
        Err(ErreurAppareil::PreuveInsuffisante)
    ));
    // Passkey récente : premier enrôlement accepté ; la même clé se représente sans effet de bord.
    let premier = enroler(victime.clone(), Utc::now()).await.expect("premier");
    let encore = enroler(victime.clone(), Utc::now())
        .await
        .expect("même clé");
    assert_eq!(premier.id, encore.id);
    // Le jeton volé (même session) présente une autre clé : refus, la clé de la victime reste liée.
    assert!(matches!(
        enroler(voleur, Utc::now()).await,
        Err(ErreurAppareil::PreuveInsuffisante)
    ));
    assert_eq!(
        ent.mob_cle_de_session(etab, session).await.unwrap(),
        Some(victime)
    );
}
