//! Socle 1 — A7 (SSO OIDC) et A8 (compteur de passkey) contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use ent_auth::Role;
use ent_oidc::testing::{FakeOidcTransport, TestIdp};
use std::sync::Arc;
use uuid::Uuid;

fn param(url: &str, k: &str) -> String {
    url::Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(key, _)| key == k)
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

struct Ctx {
    ent: PgEnt,
    etab: Uuid,
    idp: TestIdp,
    transport: Arc<FakeOidcTransport>,
    slug: String,
}

async fn ctx() -> Option<Ctx> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let etab = Uuid::new_v4();
    let mut idp = TestIdp::new();
    idp.email = format!("sso-{}@idp.test", Uuid::new_v4());
    idp.subject = format!("sub-{}", Uuid::new_v4());
    idp.client_secret = format!("secret-{}", Uuid::new_v4());
    let transport = Arc::new(FakeOidcTransport::new(idp.clone()));
    ent.set_oidc_transport(transport.clone());
    let slug = "idp-secu".to_string();
    let direction = ent
        .register_user(
            &format!("dir-{}@ent.local", Uuid::new_v4()),
            "SsoSecu1!SsoSecu",
            Some("Direction"),
            etab,
            Role::Direction.as_str(),
        )
        .await
        .expect("direction")
        .id;
    ent.upsert_oidc_provider_for_actor(
        etab,
        direction,
        Role::Direction.as_str(),
        OidcProviderParams {
            slug: slug.clone(),
            libelle: "IdP sécurité".into(),
            issuer: idp.issuer.clone(),
            client_id: idp.client_id.clone(),
            client_secret: idp.client_secret.clone(),
            scopes: None,
            redirect_uri: None,
        },
    )
    .await
    .expect("config SSO");
    ent.sso_reglage_definir_a(
        etab,
        direction,
        Role::Direction.as_str(),
        SsoReglage {
            actif: true,
            passkey_personnel: false,
        },
    )
    .await
    .expect("ouverture");
    Some(Ctx {
        ent,
        etab,
        idp,
        transport,
        slug,
    })
}

impl Ctx {
    /// Démarre un parcours et arme le faux IdP ; renvoie (state, lien navigateur).
    async fn demarrer(&self) -> (String, String) {
        let (url, lien) = self
            .ent
            .oidc_start(self.etab, &self.slug)
            .await
            .expect("start");
        self.transport.arm_nonce(&param(&url, "nonce"));
        self.transport
            .arm_code_challenge(&param(&url, "code_challenge"));
        (param(&url, "state"), lien)
    }

    /// La personne connectée lie le compte que le faux IdP affirme en ce moment.
    async fn lier(&self, user: Uuid) {
        let (url, lien) = self
            .ent
            .oidc_lier_start(self.etab, user, &self.slug)
            .await
            .expect("liaison");
        self.transport.arm_nonce(&param(&url, "nonce"));
        self.transport
            .arm_code_challenge(&param(&url, "code_challenge"));
        self.ent
            .oidc_lier_terminer(
                self.etab,
                user,
                "prof",
                "code",
                &param(&url, "state"),
                &lien,
            )
            .await
            .expect("liaison terminée");
    }

    /// Compte professeur déjà lié au fournisseur.
    async fn compte_lie(&self, email: &str) -> Uuid {
        let id = self.compte_local(email).await;
        self.lier(id).await;
        id
    }

    async fn compte_local(&self, email: &str) -> Uuid {
        self.ent
            .register_user(
                email,
                "SsoLocal1!SsoLocal",
                Some("Compte SSO"),
                self.etab,
                Role::Prof.as_str(),
            )
            .await
            .expect("compte local")
            .id
    }

    async fn secret_en_base(&self) -> String {
        sqlx::query_scalar(
            "SELECT client_secret FROM ent_oidc_provider WHERE etablissement_id=$1 AND slug=$2",
        )
        .bind(self.etab)
        .bind(&self.slug)
        .fetch_one(self.ent.pool())
        .await
        .unwrap()
    }
}

// ---- A7 : secret client chiffré ---------------------------------------------

#[tokio::test]
async fn sso_secret_client_chiffre_en_base_et_dechiffre_a_l_echange() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let en_base = c.secret_en_base().await;
    assert!(
        en_base.starts_with("enc:v1:"),
        "secret chiffré en base : {en_base}"
    );
    assert!(
        !en_base.contains(&c.idp.client_secret),
        "aucun clair en base"
    );

    // Les vues de gestion et le Debug ne divulguent rien.
    let liste = c
        .ent
        .list_oidc_providers_for_actor(c.etab, Role::Direction.as_str())
        .await
        .unwrap();
    assert!(!format!("{:?}", liste[0]).contains(&c.idp.client_secret));

    // À l'échange de code, l'IdP reçoit le secret EN CLAIR (déchiffré en mémoire).
    c.compte_lie(&c.idp.email).await;
    let (state, lien) = c.demarrer().await;
    c.ent
        .oidc_complete("code", &state, &lien)
        .await
        .expect("connexion");
    assert_eq!(
        c.transport.last_client_secret().as_deref(),
        Some(c.idp.client_secret.as_str())
    );
}

#[tokio::test]
async fn sso_secret_herite_en_clair_lu_puis_rechiffre() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    c.compte_lie(&c.idp.email).await;
    // Simule une ligne antérieure à la migration : secret en clair.
    sqlx::query(
        "UPDATE ent_oidc_provider SET client_secret=$3 WHERE etablissement_id=$1 AND slug=$2",
    )
    .bind(c.etab)
    .bind(&c.slug)
    .bind(&c.idp.client_secret)
    .execute(c.ent.pool())
    .await
    .unwrap();
    assert!(!c.secret_en_base().await.starts_with("enc:v1:"));

    // Lecture rétrocompatible : la connexion fonctionne, avec le bon secret…
    let (state, lien) = c.demarrer().await;
    c.ent
        .oidc_complete("code", &state, &lien)
        .await
        .expect("connexion avec secret hérité");
    assert_eq!(
        c.transport.last_client_secret().as_deref(),
        Some(c.idp.client_secret.as_str())
    );
    // … et la valeur est rechiffrée au passage.
    assert!(c.secret_en_base().await.starts_with("enc:v1:"));

    // Rechiffrement de masse (boot) : idempotent.
    sqlx::query("UPDATE ent_oidc_provider SET client_secret='clair-bis' WHERE etablissement_id=$1")
        .bind(c.etab)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(c.ent.rechiffrer_secrets_oidc().await.unwrap() >= 1);
    assert!(c.secret_en_base().await.starts_with("enc:v1:"));
    assert_eq!(c.ent.rechiffrer_secrets_oidc().await.unwrap(), 0);
}

// ---- Changement de fournisseur : rattachements et parcours purgés --------------

#[tokio::test]
async fn sso_changement_de_client_purge_identites_et_parcours() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    c.compte_lie(&c.idp.email).await;
    let (state, lien) = c.demarrer().await;
    c.ent
        .oidc_complete("code", &state, &lien)
        .await
        .expect("connexion");
    c.demarrer().await; // parcours laissé en attente
    let direction = c
        .ent
        .register_user(
            &format!("dir2-{}@ent.local", Uuid::new_v4()),
            "SsoSecu1!SsoSecu",
            Some("Direction"),
            c.etab,
            Role::Direction.as_str(),
        )
        .await
        .expect("direction")
        .id;
    let compter = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT (SELECT count(*) FROM ent_oidc_identity i WHERE i.provider_id = p.id),
                    (SELECT count(*) FROM ent_oidc_state s WHERE s.provider_id = p.id)
               FROM ent_oidc_provider p WHERE p.etablissement_id = $1 AND p.slug = $2",
        )
        .bind(c.etab)
        .bind(&c.slug)
        .fetch_one(c.ent.pool())
        .await
        .unwrap()
    };
    let params = |client_id: String| OidcProviderParams {
        slug: c.slug.clone(),
        libelle: "IdP sécurité".into(),
        issuer: c.idp.issuer.clone(),
        client_id,
        client_secret: c.idp.client_secret.clone(),
        scopes: None,
        redirect_uri: None,
    };
    // Permis : même émetteur et même client, rien n'est perdu.
    c.ent
        .upsert_oidc_provider_for_actor(
            c.etab,
            direction,
            Role::Direction.as_str(),
            params(c.idp.client_id.clone()),
        )
        .await
        .expect("mise à jour");
    assert_eq!(compter().await, (1, 1));
    c.ent
        .upsert_oidc_provider_for_actor(
            c.etab,
            direction,
            Role::Direction.as_str(),
            params("autre-client".into()),
        )
        .await
        .expect("changement de client");
    assert_eq!(compter().await, (0, 0));
}

// ---- X8 : jamais de rattachement sur l'adresse --------------------------------

#[tokio::test]
async fn sso_jamais_de_rattachement_sur_la_seule_adresse() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let user = c.compte_local(&c.idp.email).await;
    for verifie in [Some(false), None, Some(true)] {
        c.transport.set_email_verified(verifie);
        let (state, lien) = c.demarrer().await;
        let r = c.ent.oidc_complete("code", &state, &lien).await;
        assert!(
            matches!(r, Err(EntDbError::OidcCompteInconnu)),
            "email_verified={verifie:?} : {r:?}"
        );
    }
    let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_oidc_identity WHERE user_id=$1")
        .bind(user)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(nb, 0, "aucun rattachement créé");

    // La personne connectée lie son compte : la connexion ouvre alors sa session.
    c.lier(user).await;
    let (state, lien) = c.demarrer().await;
    match c
        .ent
        .oidc_complete("code", &state, &lien)
        .await
        .expect("connexion")
    {
        LoginOutcome::Session(s) => assert_eq!(s.user_id, user),
        other => panic!("session attendue : {other:?}"),
    }
    // MB0 (M5) : le SSO est toujours une session web (durée web, délai d'inactivité), jamais « mobile ».
    let (state, lien) = c.demarrer().await;
    match c
        .ent
        .oidc_complete("code", &state, &lien)
        .await
        .expect("SSO")
    {
        LoginOutcome::Session(s) => {
            assert_eq!(s.client, ClientSession::Web);
            assert_eq!(s.assurance, AssuranceSession::Sso);
            assert!(s.expires_at - chrono::Utc::now() <= chrono::Duration::hours(13));
        }
        other => panic!("session attendue : {other:?}"),
    }
    // Lié par `sub` : l'état de l'adresse n'a plus d'importance.
    c.transport.set_email_verified(None);
    let (state, lien) = c.demarrer().await;
    assert!(matches!(
        c.ent.oidc_complete("code", &state, &lien).await,
        Ok(LoginOutcome::Session(_))
    ));
}

// ---- A7 : state lié au navigateur -------------------------------------------

#[tokio::test]
async fn sso_retour_lie_au_navigateur_et_a_usage_unique() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    c.compte_lie(&c.idp.email).await;

    // Autre navigateur (cookie différent), cookie absent, cookie vide : refus.
    for mauvais in ["autre-navigateur", "", "   "] {
        let (state, _lien) = c.demarrer().await;
        let r = c.ent.oidc_complete("code", &state, mauvais).await;
        assert!(
            matches!(r, Err(EntDbError::OidcStateInvalide)),
            "{mauvais:?} → {r:?}"
        );
    }
    // Un refus consomme le state : le bon navigateur ne peut pas le « rattraper ».
    let (state, lien) = c.demarrer().await;
    assert!(c.ent.oidc_complete("code", &state, "x").await.is_err());
    assert!(matches!(
        c.ent.oidc_complete("code", &state, &lien).await,
        Err(EntDbError::OidcStateInvalide)
    ));
    // Le cookie d'un parcours n'ouvre pas le state d'un autre parcours.
    let (state_a, lien_a) = c.demarrer().await;
    let (state_b, lien_b) = c.demarrer().await;
    assert!(c
        .ent
        .oidc_complete("code", &state_a, &lien_b)
        .await
        .is_err());
    assert!(c
        .ent
        .oidc_complete("code", &state_b, &lien_a)
        .await
        .is_err());

    // Parcours nominal puis rejeu.
    let (state, lien) = c.demarrer().await;
    assert!(matches!(
        c.ent.oidc_complete("code", &state, &lien).await,
        Ok(LoginOutcome::Session(_))
    ));
    assert!(
        c.ent.oidc_complete("code", &state, &lien).await.is_err(),
        "rejeu refusé"
    );

    // État antérieur à la migration (sans binding_hash) : refusé.
    let (state, lien) = c.demarrer().await;
    sqlx::query("UPDATE ent_oidc_state SET binding_hash=NULL WHERE etablissement_id=$1")
        .bind(c.etab)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(c.ent.oidc_complete("code", &state, &lien).await.is_err());
}

// ---- A8 : compteur de signature ---------------------------------------------

#[tokio::test]
async fn passkey_compteur_regresse_refuse_journalise_et_non_ecrase() {
    use ent_auth::{CreationChallengeResponse, RequestChallengeResponse};
    use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
    use webauthn_authenticator_rs::softpasskey::SoftPasskey;

    let url = match std::env::var("ENT_DATABASE_URL") {
        Ok(u) => u,
        Err(_) => return eprintln!("skip: ENT_DATABASE_URL"),
    };
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let etab = Uuid::new_v4();
    let email = format!("clone-{}@ent.local", Uuid::new_v4());
    let user = ent
        .register_user(
            &email,
            "CloneLocal1!Clone",
            Some("Claire Clone"),
            etab,
            Role::Prof.as_str(),
        )
        .await
        .expect("compte");
    let mut dev = WebauthnAuthenticator::new(SoftPasskey::new(true));
    let origin = url::Url::parse("http://localhost:3000").unwrap();
    let (reg_token, options) = ent
        .passkey_register_start_for_actor(etab, user.id)
        .await
        .unwrap();
    let ccr: CreationChallengeResponse = serde_json::from_value(options).unwrap();
    let reg = dev.do_registration(origin.clone(), ccr).unwrap();
    ent.passkey_register_finish_for_actor(etab, user.id, &reg_token, &reg, Some("Clé".into()))
        .await
        .unwrap();

    async fn tenter(
        ent: &PgEnt,
        dev: &mut WebauthnAuthenticator<SoftPasskey>,
        origin: &url::Url,
        etab: Uuid,
        email: &str,
    ) -> Result<crate::auth_repo::SessionInfo, EntDbError> {
        let (t, opts, _) = ent.passkey_login_start(etab, email).await.unwrap().unwrap();
        let rcr: RequestChallengeResponse = serde_json::from_value(opts).unwrap();
        let assertion = dev.do_authentication(origin.clone(), rcr).unwrap();
        ent.passkey_login_finish(&t, &assertion).await
    }

    // Connexions normales : le compteur progresse (1, 2).
    for _ in 0..2 {
        tenter(&ent, &mut dev, &origin, etab, &email)
            .await
            .expect("connexion normale");
    }
    let lire_compteur = || async {
        let v: serde_json::Value =
            sqlx::query_scalar("SELECT passkey FROM ent_passkey_credential WHERE user_id=$1")
                .bind(user.id)
                .fetch_one(ent.pool())
                .await
                .unwrap();
        v.pointer("/cred/counter").and_then(|c| c.as_u64()).unwrap()
    };
    assert_eq!(lire_compteur().await, 2);

    // Un clone a fait monter le compteur côté serveur à 1000 : l'original recule.
    sqlx::query(
        "UPDATE ent_passkey_credential SET passkey = jsonb_set(passkey, '{cred,counter}', '1000') WHERE user_id=$1",
    )
    .bind(user.id)
    .execute(ent.pool())
    .await
    .unwrap();
    let r = tenter(&ent, &mut dev, &origin, etab, &email).await;
    assert!(
        matches!(
            r,
            Err(EntDbError::Passkey(
                ent_auth::PasskeyError::PossibleCompromise
            ))
        ),
        "compteur régressé refusé : {r:?}"
    );
    assert_eq!(
        lire_compteur().await,
        1000,
        "le compteur n'est jamais abaissé"
    );
    let msg = r.unwrap_err().to_string();
    assert!(
        msg.contains("authentification par passkey refusée"),
        "{msg}"
    );

    let nb: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id=$1 AND action='passkey_compteur_regresse'",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(nb, 1, "la régression est journalisée");
}

// ---- X8 : éteinte par défaut, parcours de liaison étanche ----------------------

#[tokio::test]
async fn sso_eteint_rien_ne_part_ni_ne_revient() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let user = c.compte_lie(&c.idp.email).await;
    let (state, lien) = c.demarrer().await;
    let direction = c
        .ent
        .register_user(
            &format!("dir3-{}@ent.local", Uuid::new_v4()),
            "SsoSecu1!SsoSecu",
            Some("Direction"),
            c.etab,
            Role::Direction.as_str(),
        )
        .await
        .expect("direction")
        .id;
    c.ent
        .sso_reglage_definir_a(
            c.etab,
            direction,
            Role::Direction.as_str(),
            SsoReglage {
                actif: false,
                passkey_personnel: false,
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .list_oidc_providers_public(c.etab)
        .await
        .unwrap()
        .is_empty());
    assert!(c.ent.oidc_start(c.etab, &c.slug).await.is_err());
    assert!(c.ent.oidc_lier_start(c.etab, user, &c.slug).await.is_err());
    // Un parcours déjà ouvert ne se termine plus.
    assert!(c.ent.oidc_complete("code", &state, &lien).await.is_err());
    // Un établissement qui n'a rien réglé est éteint.
    assert!(
        !c.ent
            .sso_reglage_a(Uuid::new_v4(), Role::Direction.as_str())
            .await
            .unwrap()
            .actif
    );
    assert!(matches!(
        c.ent.sso_reglage_a(c.etab, Role::Prof.as_str()).await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn sso_liaison_et_connexion_ne_se_confondent_pas() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let user = c.compte_local(&c.idp.email).await;
    // Un parcours de liaison ne connecte personne.
    let (url, lien) = c.ent.oidc_lier_start(c.etab, user, &c.slug).await.unwrap();
    assert!(param(&url, "state").starts_with("lier."));
    assert!(c
        .ent
        .oidc_complete("code", &param(&url, "state"), &lien)
        .await
        .is_err());
    // Il ne se termine que par celui qui l'a lancé.
    let autre = c
        .compte_local(&format!("autre-{}@ent.local", Uuid::new_v4()))
        .await;
    let (url, lien) = c.ent.oidc_lier_start(c.etab, user, &c.slug).await.unwrap();
    assert!(c
        .ent
        .oidc_lier_terminer(c.etab, autre, "prof", "code", &param(&url, "state"), &lien)
        .await
        .is_err());
    // Un compte externe déjà lié n'est pas repris par un autre.
    c.lier(user).await;
    let (url, lien) = c.ent.oidc_lier_start(c.etab, autre, &c.slug).await.unwrap();
    c.transport.arm_nonce(&param(&url, "nonce"));
    c.transport
        .arm_code_challenge(&param(&url, "code_challenge"));
    assert!(matches!(
        c.ent
            .oidc_lier_terminer(c.etab, autre, "prof", "code", &param(&url, "state"), &lien)
            .await,
        Err(EntDbError::OidcCompteInconnu)
    ));
    // Un seul compte externe par fournisseur : lier le nouveau retire l'ancien.
    c.transport.set_subject("nouveau-sujet");
    c.lier(user).await;
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_oidc_identity WHERE user_id = $1")
        .bind(user)
        .fetch_one(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(n, 1);
    c.transport.set_subject(&c.idp.subject);
    let (state, lien) = c.demarrer().await;
    assert!(
        matches!(
            c.ent.oidc_complete("code", &state, &lien).await,
            Err(EntDbError::OidcCompteInconnu)
        ),
        "ancien compte externe"
    );
    c.lier(user).await;
    // Le titulaire peut délier : la connexion est alors refusée.
    assert_eq!(
        c.ent.sso_mes_liens_a(c.etab, user).await.unwrap(),
        vec![c.slug.clone()]
    );
    assert!(c
        .ent
        .sso_delier_a(c.etab, user, "prof", &c.slug)
        .await
        .unwrap());
    let (state, lien) = c.demarrer().await;
    assert!(matches!(
        c.ent.oidc_complete("code", &state, &lien).await,
        Err(EntDbError::OidcCompteInconnu)
    ));
}

/// Un établissement qui se servait déjà de son fournisseur avant X8 garde la connexion ; un autre reste éteint.
#[tokio::test]
async fn sso_deja_utilise_reste_ouvert_apres_la_migration() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let migration = include_str!("../../../migrations/7655_sso_reglage.sql");
    let oublier = || async {
        sqlx::query("DELETE FROM ent_sso_reglage WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool())
            .await
            .unwrap();
        sqlx::raw_sql(migration)
            .execute(c.ent.pool())
            .await
            .unwrap();
        c.ent
            .sso_reglage_a(c.etab, Role::Direction.as_str())
            .await
            .unwrap()
    };
    assert!(
        !oublier().await.actif,
        "fournisseur déclaré, jamais utilisé : éteint"
    );
    c.ent
        .sso_reglage_definir_a(
            c.etab,
            Uuid::new_v4(),
            Role::Direction.as_str(),
            SsoReglage {
                actif: true,
                passkey_personnel: false,
            },
        )
        .await
        .unwrap();
    let user = c.compte_lie(&c.idp.email).await;
    assert!(oublier().await.actif, "déjà utilisé : reste ouvert");
    let (state, lien) = c.demarrer().await;
    assert!(
        matches!(c.ent.oidc_complete("code", &state, &lien).await, Ok(crate::LoginOutcome::Session(s)) if s.user_id == user)
    );
    // Rejouée, elle ne rallume pas ce que la direction a éteint.
    c.ent
        .sso_reglage_definir_a(
            c.etab,
            Uuid::new_v4(),
            Role::Direction.as_str(),
            SsoReglage {
                actif: false,
                passkey_personnel: true,
            },
        )
        .await
        .unwrap();
    sqlx::raw_sql(migration)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(
        !c.ent
            .sso_reglage_a(c.etab, Role::Direction.as_str())
            .await
            .unwrap()
            .actif
    );
}

/// ITP-77, ITP-81, ITP-135 : la direction suspend, réactive, révoque ; chaque refus est journalisé sans donnée du
/// fournisseur.
#[tokio::test]
async fn sso_suspension_revocation_et_journal_des_refus() {
    let Some(c) = ctx().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (c.etab, Role::Direction.as_str());
    let direction: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = $2",
    )
    .bind(etab)
    .bind(dir)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    let prof = c
        .compte_lie(&format!("prof-{}@ent.local", Uuid::new_v4()))
        .await;
    let (state, lien) = c.demarrer().await;
    assert!(c.ent.oidc_complete("code", &state, &lien).await.is_ok());

    let liens = c.ent.sso_liens_etablissement_a(etab, dir).await.unwrap();
    let l = liens
        .iter()
        .find(|l| l.user_id == prof)
        .expect("lien listé");
    assert!(c.ent.sso_liens_etablissement_a(etab, "prof").await.is_err());
    assert!(c
        .ent
        .sso_suspendre_a(etab, prof, "prof", l.id, "essai interdit")
        .await
        .is_err());
    assert!(
        c.ent
            .sso_suspendre_a(etab, direction, dir, l.id, "x")
            .await
            .is_err(),
        "motif trop court"
    );
    c.ent
        .sso_suspendre_a(etab, direction, dir, l.id, "téléphone perdu")
        .await
        .unwrap();
    let ouvertes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_session WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(prof)
    .fetch_one(c.ent.pool())
    .await
    .unwrap();
    assert_eq!(ouvertes, 0, "sessions fermées");
    let (state, lien) = c.demarrer().await;
    assert!(matches!(
        c.ent.oidc_complete("code", &state, &lien).await,
        Err(EntDbError::OidcCompteInconnu)
    ));
    // La personne ne peut ni délier pour relier, ni relier par-dessus.
    assert!(!c
        .ent
        .sso_delier_a(etab, prof, "prof", &c.slug)
        .await
        .unwrap());
    let (url, lien) = c.ent.oidc_lier_start(etab, prof, &c.slug).await.unwrap();
    c.transport.arm_nonce(&param(&url, "nonce"));
    c.transport
        .arm_code_challenge(&param(&url, "code_challenge"));
    let relie = c
        .ent
        .oidc_lier_terminer(etab, prof, "prof", "code", &param(&url, "state"), &lien)
        .await;
    assert!(matches!(relie, Err(EntDbError::Forbidden)), "{relie:?}");

    c.ent
        .sso_reactiver_a(etab, direction, dir, l.id)
        .await
        .unwrap();
    let (state, lien) = c.demarrer().await;
    assert!(c.ent.oidc_complete("code", &state, &lien).await.is_ok());

    c.ent
        .sso_revoquer_a(etab, direction, dir, l.id, "départ de l'agent")
        .await
        .unwrap();
    let (state, lien) = c.demarrer().await;
    assert!(c.ent.oidc_complete("code", &state, &lien).await.is_err());

    let refus = c.ent.sso_refus_a(etab, dir).await.unwrap();
    assert!(refus
        .iter()
        .any(|r| r.motif == "suspendu" && r.personne.is_some()));
    assert!(refus
        .iter()
        .any(|r| r.motif == "inconnu" && r.personne.is_none()));
    assert!(c.ent.sso_refus_a(etab, "prof").await.is_err());
}
