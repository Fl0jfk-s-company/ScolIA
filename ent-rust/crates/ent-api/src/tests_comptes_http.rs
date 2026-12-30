//! Socle 1 (A8, A9) et socle 6 (P0, P1) par HTTP : codes de secours, confirmation par passkey, politique de délai,
//! accès affiché sur la fiche d'un agent, identité corrigée sans toucher au téléphone. Base locale.

use super::*;
use crate::tests_l3::{appel, etat, inscrire, Compte, MDP};
use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::{Url, WebauthnAuthenticator};
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

type Appareil = WebauthnAuthenticator<SoftPasskey>;

fn origine() -> Url {
    Url::parse("http://localhost:3000").unwrap()
}

async fn enroler(app: &axum::Router, c: &Compte) -> Appareil {
    let (st, d) = appel(
        app,
        "POST",
        "/auth/passkey/register/start",
        Some(&c.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{d}");
    let mut cle = WebauthnAuthenticator::new(SoftPasskey::new(true));
    let ccr: ent_auth::CreationChallengeResponse =
        serde_json::from_value(d["options"].clone()).unwrap();
    let reg = cle.do_registration(origine(), ccr).unwrap();
    let (st, r) = appel(
        app,
        "POST",
        "/auth/passkey/register/finish",
        Some(&c.jeton),
        Some(
            json!({"token": d["token"], "credential": reg, "name": "Clé", "current_password": MDP}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{r}");
    cle
}

#[tokio::test]
async fn codes_de_secours_et_confirmation_par_passkey() {
    let Some((state, _)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let prof = inscrire(&app, etab, "prof").await;
    let (st, _) = appel(&app, "GET", "/auth/codes-secours", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let mut cle = enroler(&app, &prof).await;
    let (st, e) = appel(&app, "GET", "/auth/codes-secours", Some(&prof.jeton), None).await;
    assert_eq!((st, &e["restants"]), (StatusCode::OK, &json!(0)));
    let (st, _) = appel(
        &app,
        "POST",
        "/auth/codes-secours",
        Some(&prof.jeton),
        Some(json!({"current_password": "faux-mot-de-passe"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // La passkey remplace le mot de passe actuel, une seule fois.
    let (st, d) = appel(
        &app,
        "POST",
        "/auth/passkey/confirmer/start",
        Some(&prof.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{d}");
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(d["options"].clone()).unwrap();
    let assertion = cle.do_authentication(origine(), rcr).unwrap();
    let (st, p) = appel(
        &app,
        "POST",
        "/auth/passkey/confirmer/finish",
        Some(&prof.jeton),
        Some(json!({"token": d["token"], "credential": assertion})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{p}");
    let corps = json!({"current_password": p["preuve"]});
    let (st, c) = appel(
        &app,
        "POST",
        "/auth/codes-secours",
        Some(&prof.jeton),
        Some(corps.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{c}");
    let (st, _) = appel(
        &app,
        "POST",
        "/auth/codes-secours",
        Some(&prof.jeton),
        Some(corps),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "preuve déjà utilisée");

    // Connexion : mot de passe seul → défi ; avec un code → session ; le même code ne resert pas.
    let entree = |code: Option<&str>| {
        Some(
            json!({"email": prof.email, "password": MDP, "etablissement_id": etab, "code_secours": code}),
        )
    };
    let (st, r) = appel(&app, "POST", "/auth/login", None, entree(None)).await;
    assert_eq!((st, &r["mfa_required"]), (StatusCode::OK, &json!(true)));
    let code = c["codes"][0].as_str().unwrap();
    let (st, r) = appel(&app, "POST", "/auth/login", None, entree(Some(code))).await;
    assert_eq!(
        (st, &r["mfa_required"]),
        (StatusCode::OK, &json!(false)),
        "{r}"
    );
    let (st, _) = appel(&app, "POST", "/auth/login", None, entree(Some(code))).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn la_politique_garde_le_delai_quand_il_n_est_pas_envoye() {
    let Some((state, _)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let u = "/etablissement/securite";
    let (st, p) = appel(
        &app,
        "PUT",
        u,
        Some(&dir.jeton),
        Some(json!({"passkey_obligatoire_roles": [], "passkey_reset_delai_heures": 24})),
    )
    .await;
    assert_eq!(
        (st, &p["passkey_reset_delai_heures"]),
        (StatusCode::OK, &json!(24))
    );
    let (st, p) = appel(
        &app,
        "PUT",
        u,
        Some(&dir.jeton),
        Some(json!({"passkey_obligatoire_roles": []})),
    )
    .await;
    assert_eq!(
        (st, &p["passkey_reset_delai_heures"]),
        (StatusCode::OK, &json!(24))
    );
    let (st, _) = appel(
        &app,
        "PUT",
        u,
        Some(&dir.jeton),
        Some(json!({"passkey_obligatoire_roles": [], "passkey_reset_delai_heures": 3})),
    )
    .await;
    assert!(st.is_client_error());
}

#[tokio::test]
async fn la_fiche_montre_l_acces_et_l_identite_garde_le_telephone() {
    let Some((state, _)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let base = sqlx::PgPool::connect(&crate::tests_l3::url_locale().expect("ENT_DATABASE_URL"))
        .await
        .unwrap();
    let (agent, personne): (Uuid, Uuid) = {
        let mut tx = ent_db::TenantTx::begin(&base, etab).await.unwrap();
        sqlx::query_as(
            "SELECT a.id, p.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND p.user_id = $2",
        )
        .bind(etab).bind(prof.id).fetch_one(&mut *tx).await.unwrap()
    };
    let telephone = || async {
        let mut tx = ent_db::TenantTx::begin(&base, etab).await.unwrap();
        let (t,): (Option<String>,) = sqlx::query_as(
            "SELECT telephone FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(personne)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        t
    };
    let uri = format!("/personnels/agents/{agent}");
    let (st, f) = appel(&app, "GET", &uri, Some(&dir.jeton), None).await;
    assert_eq!(st, StatusCode::OK, "{f}");
    assert_eq!(f["acces"]["etat"], json!("ouvert"));
    assert_eq!(f["acces"]["gerable"], json!(true));

    let id = format!("{uri}/identite");
    let (st, r) = appel(
        &app,
        "PUT",
        &id,
        Some(&dir.jeton),
        Some(json!({"nom": "Rogue", "telephone": "0600000000"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let avant = telephone().await;
    assert!(avant.is_some());
    let (st, r) = appel(
        &app,
        "PUT",
        &id,
        Some(&dir.jeton),
        Some(json!({"nom": "Rogue", "prenom": "Severus", "coordonnees_inchangees": true})),
    )
    .await;
    assert_eq!((st, &r["prenom"]), (StatusCode::OK, &json!("Severus")));
    assert_eq!(telephone().await, avant, "le téléphone ne bouge pas");

    let (st, _) = appel(
        &app,
        "POST",
        &format!("/etablissement/personnel/{}/acces/suspendre", prof.id),
        Some(&dir.jeton),
        Some(json!({"motif": "conge"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (_, f) = appel(&app, "GET", &uri, Some(&dir.jeton), None).await;
    assert_eq!(f["acces"]["etat"], json!("suspendu"));
}
