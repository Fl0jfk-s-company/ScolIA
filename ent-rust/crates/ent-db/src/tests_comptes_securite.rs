//! Socle 1, lots A8 et A9 : codes de secours, appareils connus, confirmation par passkey, délai de réinitialisation.
//! Base locale de labo.

use super::*;
use crate::comptes_securite::{Confirmation, PREFIXE_PREUVE};
use crate::comptes_securite_repo::Reconnaissance;
use ent_auth::{CreationChallengeResponse, RequestChallengeResponse, Role};
use uuid::Uuid;
use webauthn_authenticator_rs::prelude::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

const MDP: &str = "Lanterne-verte-42-lune";

type Cle = WebauthnAuthenticator<SoftPasskey>;

struct Compte {
    id: Uuid,
    email: String,
    cle: Cle,
}

fn origine() -> url::Url {
    url::Url::parse("http://localhost:3000").unwrap()
}

async fn ent() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_mail_dry_run();
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: Role) -> Compte {
    let email = format!("sec-{}@ent.local", Uuid::new_v4().simple());
    let id = ent
        .register_user(&email, MDP, Some("Claire Clé"), etab, role.as_str())
        .await
        .expect("compte")
        .id;
    Compte {
        id,
        email,
        cle: WebauthnAuthenticator::new(SoftPasskey::new(true)),
    }
}

async fn enroler(ent: &PgEnt, etab: Uuid, c: &mut Compte) {
    let (jeton, options) = ent
        .passkey_register_start_for_actor(etab, c.id)
        .await
        .unwrap();
    let ccr: CreationChallengeResponse = serde_json::from_value(options).unwrap();
    let reg = c.cle.do_registration(origine(), ccr).unwrap();
    ent.passkey_register_finish_for_actor(etab, c.id, &jeton, &reg, None)
        .await
        .unwrap();
}

async fn secours(
    ent: &PgEnt,
    etab: Uuid,
    c: &Compte,
    mdp: &str,
    code: &str,
) -> Result<LoginOutcome, EntDbError> {
    ent.connexion_code_secours(&c.email, mdp, etab, Some("192.0.2.7"), None, code)
        .await
}

#[tokio::test]
async fn codes_de_secours_une_seule_fois_chacun() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let mut c = compte(&ent, etab, Role::Prof).await;
    let role = Role::Prof.as_str();

    // Sans passkey, les codes n'ont pas d'objet ; sans mot de passe exact, rien.
    assert!(matches!(
        ent.codes_secours_creer(etab, c.id, role, MDP).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    enroler(&ent, etab, &mut c).await;
    assert!(matches!(
        ent.codes_secours_creer(etab, c.id, role, "Autre-chose-99")
            .await,
        Err(EntDbError::MotDePasseActuelInvalide)
    ));

    let codes = ent
        .codes_secours_creer(etab, c.id, role, MDP)
        .await
        .unwrap();
    assert_eq!(codes.len(), 10);
    assert_eq!(ent.codes_secours_etat(c.id).await.unwrap().restants, 10);
    let en_base: Vec<String> =
        sqlx::query_scalar("SELECT code_hash FROM ent_code_secours WHERE user_id = $1")
            .bind(c.id)
            .fetch_all(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        en_base
            .iter()
            .all(|h| !codes.iter().any(|k| h.contains(k.as_str()))),
        "seule l'empreinte est gardée"
    );

    // Le mot de passe reste nécessaire, et le code d'un autre compte ne sert à rien.
    assert!(secours(&ent, etab, &c, "Autre-chose-99", &codes[0])
        .await
        .is_err());
    let mut autre = compte(&ent, etab, Role::Prof).await;
    enroler(&ent, etab, &mut autre).await;
    assert!(secours(&ent, etab, &autre, MDP, &codes[0]).await.is_err());
    assert_eq!(
        ent.codes_secours_etat(c.id).await.unwrap().restants,
        10,
        "un refus ne consomme rien"
    );

    // Recopié en minuscules avec des espaces : accepté, une fois.
    let recopie = codes[0].to_lowercase().replace('-', " ");
    assert!(matches!(
        secours(&ent, etab, &c, MDP, &recopie).await,
        Ok(LoginOutcome::Session(_))
    ));
    assert!(
        secours(&ent, etab, &c, MDP, &codes[0]).await.is_err(),
        "déjà servi"
    );
    assert_eq!(ent.codes_secours_etat(c.id).await.unwrap().restants, 9);

    // Un nouveau jeu annule l'ancien.
    let neufs = ent
        .codes_secours_creer(etab, c.id, role, MDP)
        .await
        .unwrap();
    assert!(secours(&ent, etab, &c, MDP, &codes[1]).await.is_err());
    assert!(secours(&ent, etab, &c, MDP, &neufs[0]).await.is_ok());
}

#[tokio::test]
async fn deviner_un_code_se_bloque_sans_bloquer_la_connexion_normale() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let mut c = compte(&ent, etab, Role::Prof).await;
    enroler(&ent, etab, &mut c).await;
    let bon = ent
        .codes_secours_creer(etab, c.id, "prof", MDP)
        .await
        .unwrap()
        .remove(0);
    for _ in 0..5 {
        assert!(secours(&ent, etab, &c, MDP, "2222-3333-4444")
            .await
            .is_err());
    }
    assert!(
        matches!(
            secours(&ent, etab, &c, MDP, &bon).await,
            Err(EntDbError::Auth(ent_auth::AuthError::TooManyAttempts))
        ),
        "même le bon code attend"
    );
    assert!(matches!(
        ent.login_start_client(
            &c.email,
            MDP,
            etab,
            Some("192.0.2.7"),
            ClientSession::Web,
            None
        )
        .await,
        Ok(LoginOutcome::PasskeyRequired { .. })
    ));
}

#[tokio::test]
async fn confirmation_par_passkey_vaut_le_mot_de_passe_une_seule_fois() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let mut c = compte(&ent, etab, Role::Direction).await;
    let autre = compte(&ent, etab, Role::Direction).await;
    enroler(&ent, etab, &mut c).await;

    let (jeton, options, _) = ent.passkey_confirmer_debut(etab, c.id).await.unwrap();
    let rcr: RequestChallengeResponse = serde_json::from_value(options).unwrap();
    let reponse = c.cle.do_authentication(origine(), rcr).unwrap();
    // Le défi d'une confirmation n'ouvre pas de session, et une autre personne ne peut pas s'en servir.
    assert!(ent.passkey_login_finish(&jeton, &reponse).await.is_err());
    let preuve = ent
        .passkey_confirmer_fin(etab, c.id, &jeton, &reponse)
        .await
        .unwrap();
    assert!(preuve.starts_with(PREFIXE_PREUVE));
    assert!(
        ent.passkey_confirmer_fin(etab, c.id, &jeton, &reponse)
            .await
            .is_err(),
        "défi déjà consommé"
    );

    ent.verifier_mot_de_passe_actuel(etab, c.id, &preuve)
        .await
        .expect("vaut le mot de passe");
    assert!(
        ent.verifier_mot_de_passe_actuel(etab, c.id, &preuve)
            .await
            .is_err(),
        "une seule fois"
    );

    let p2 = ent.creer_preuve(etab, c.id).await.unwrap();
    assert!(
        ent.verifier_mot_de_passe_actuel(etab, autre.id, &p2)
            .await
            .is_err(),
        "pas pour une autre personne"
    );
    let p3 = ent.creer_preuve(etab, c.id).await.unwrap();
    sqlx::query("UPDATE ent_passkey_challenge SET expires_at = now() - interval '1 second' WHERE user_id = $1 AND kind = 'preuve'")
        .bind(c.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.verifier_mot_de_passe_actuel(etab, c.id, &p3)
            .await
            .is_err(),
        "périmée"
    );

    // Un geste qui ne doit jamais être empêché : la confirmation dit seulement si elle est forte.
    let p4 = ent.creer_preuve(etab, c.id).await.unwrap();
    assert_eq!(
        ent.confirmation_ou_repli(etab, c.id, Some(&p4)).await,
        Confirmation::Forte
    );
    assert_eq!(
        ent.confirmation_ou_repli(etab, c.id, Some(MDP)).await,
        Confirmation::Forte
    );
    for sans in [None, Some(""), Some(p4.as_str()), Some("Autre-chose-99")] {
        assert_eq!(
            ent.confirmation_ou_repli(etab, c.id, sans).await,
            Confirmation::Repli
        );
    }
}

#[tokio::test]
async fn un_appareil_nouveau_se_remarque_a_partir_du_deuxieme() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let c = compte(&ent, etab, Role::Parent).await;
    let r = |f: &'static str| ent.securite_comptes.reconnaitre(c.id, f);
    assert_eq!(
        r("Firefox sur Windows").await.unwrap(),
        Reconnaissance::Premier
    );
    assert_eq!(
        r("Firefox sur Windows").await.unwrap(),
        Reconnaissance::Connu
    );
    assert_eq!(
        r("Safari sur iPhone ou iPad").await.unwrap(),
        Reconnaissance::Nouveau
    );
    assert_eq!(
        r("Safari sur iPhone ou iPad").await.unwrap(),
        Reconnaissance::Connu
    );

    // Par la connexion : l'appareil est retenu tel qu'une personne le reconnaît.
    let ua = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    ent.login_start_client(
        &c.email,
        MDP,
        etab,
        None,
        ClientSession::Web,
        Some(ua.into()),
    )
    .await
    .unwrap();
    assert_eq!(r("Chrome sur Linux").await.unwrap(), Reconnaissance::Connu);
}

#[tokio::test]
async fn une_empreinte_ancienne_est_refaite_a_la_connexion() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let c = compte(&ent, etab, Role::Prof).await;
    let empreinte = || async {
        sqlx::query_scalar::<_, String>("SELECT password_hash FROM ent_user WHERE id = $1")
            .bind(c.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
    };
    let avant = empreinte().await;
    ent.login_start_client(&c.email, MDP, etab, None, ClientSession::Web, None)
        .await
        .unwrap();
    assert_eq!(empreinte().await, avant, "à jour : inchangée");
    // Une écriture concurrente (mot de passe changé entre-temps) n'est jamais écrasée.
    ent.securite_comptes
        .remplacer_empreinte(c.id, "autre", "écrasée")
        .await
        .unwrap();
    assert_eq!(empreinte().await, avant);
}

#[tokio::test]
async fn la_direction_reinitialise_tout_de_suite_ou_apres_le_delai_choisi() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, Role::Direction).await;
    let mut prof = compte(&ent, etab, Role::Prof).await;
    enroler(&ent, etab, &mut prof).await;
    ent.codes_secours_creer(etab, prof.id, "prof", MDP)
        .await
        .unwrap();
    const BASE: &str = "https://ent.test";

    assert!(matches!(
        ent.reset_passkeys_direction(etab, prof.id, "prof", dir.id, BASE)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .reset_passkeys_direction(etab, dir.id, "direction", prof.id, BASE)
        .await
        .unwrap();
    assert_eq!(
        (r.retirees, r.effectif_le),
        (1, None),
        "effet immédiat par défaut"
    );
    assert_eq!(
        ent.codes_secours_etat(prof.id).await.unwrap().restants,
        0,
        "les codes partent avec les passkeys"
    );

    // Délai de 4 heures : la clé fonctionne encore, la personne peut annuler.
    assert!(matches!(
        ent.definir_politique_securite_for_actor(etab, dir.id, "direction", &[], Some(3))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    ent.definir_politique_securite_for_actor(etab, dir.id, "direction", &[], Some(4))
        .await
        .unwrap();
    let p = ent
        .definir_politique_securite_for_actor(etab, dir.id, "direction", &[], None)
        .await
        .unwrap();
    assert_eq!(p.passkey_reset_delai_heures, 4, "absent : inchangé");
    enroler(&ent, etab, &mut prof).await;
    let r = ent
        .reset_passkeys_direction(etab, dir.id, "direction", prof.id, BASE)
        .await
        .unwrap();
    assert_eq!(r.retirees, 0);
    let dans = r.effectif_le.expect("date d'effet") - chrono::Utc::now();
    assert!((230..=240).contains(&dans.num_minutes()), "{dans}");
    assert_eq!(ent.count_passkeys_for_user(prof.id).await.unwrap(), 1);
    assert!(matches!(
        ent.reset_passkeys_direction(etab, dir.id, "direction", prof.id, BASE)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn un_mot_de_passe_trop_connu_est_refuse_partout() {
    let Some(ent) = ent().await else { return };
    let etab = Uuid::new_v4();
    let email = format!("sec-{}@ent.local", Uuid::new_v4().simple());
    let refus =
        |e: EntDbError| matches!(e, EntDbError::Auth(ent_auth::AuthError::PasswordTropConnu));
    assert!(refus(
        ent.register_user(&email, "MotDePasse2026!", None, etab, "prof")
            .await
            .unwrap_err()
    ));
    let c = compte(&ent, etab, Role::Prof).await;
    assert!(refus(
        ent.auth_repo()
            .change_password(c.id, MDP, "Azerty123456")
            .await
            .unwrap_err()
            .into()
    ));
}

/// Récupération de passkey confirmée par la personne : le délai court.
async fn recuperation_en_attente(ent: &PgEnt, etab: Uuid, user: Uuid, annul: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_recuperation_passkey
            (id, user_id, etablissement_id, statut, confirm_hash, confirm_expires_at, annul_hash, confirmed_at, effective_at, final_expires_at)
         VALUES ($1, $2, $3, 'en_attente', $4, now() + interval '1 hour', $5, now(), now() + interval '24 hours', now() + interval '96 hours')",
    )
    .bind(id)
    .bind(user)
    .bind(etab)
    .bind(Uuid::new_v4().to_string())
    .bind(ent_auth::hash_token(annul))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn acces_de_secours_ici_seulement_une_fois_et_clos_avec_la_recuperation() {
    use ent_types::personnels_temporaires::OuvrirSecoursBody;

    let Some(ent) = ent().await else { return };
    let (etab, ailleurs) = (Uuid::new_v4(), Uuid::new_v4());
    let annuler = |n: u8| format!("annuler-{n}-{etab}");
    let dir = compte(&ent, etab, Role::Direction).await;
    let dir_ailleurs = compte(&ent, ailleurs, Role::Direction).await;
    let mut c = compte(&ent, etab, Role::Prof).await;
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'prof', now())")
        .bind(c.id)
        .bind(ailleurs)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    enroler(&ent, etab, &mut c).await;
    let demande = |mdp: &str, heures| OuvrirSecoursBody {
        heures,
        current_password: mdp.into(),
    };
    let conflit = |e: &EntDbError| matches!(e, EntDbError::Refus(RefusMetier::Conflit, _));

    // Pas de récupération en cours : rien à secourir.
    assert!(
        !ent.secours_etat_for_actor(etab, dir.id, "direction", c.id)
            .await
            .unwrap()
            .possible
    );
    assert!(ent
        .secours_ouvrir_for_actor(etab, dir.id, "direction", c.id, &demande(MDP, 24))
        .await
        .is_err_and(|e| conflit(&e)));

    recuperation_en_attente(&ent, etab, c.id, &annuler(1)).await;
    assert!(
        ent.secours_etat_for_actor(etab, dir.id, "direction", c.id)
            .await
            .unwrap()
            .possible
    );
    // Un professeur n'ouvre rien ; la direction confirme par son mot de passe ; 48 h au plus.
    assert!(matches!(
        ent.secours_ouvrir_for_actor(etab, c.id, "prof", c.id, &demande(MDP, 24))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.secours_ouvrir_for_actor(
            etab,
            dir.id,
            "direction",
            c.id,
            &demande("Autre-chose-99", 24)
        )
        .await,
        Err(EntDbError::MotDePasseActuelInvalide)
    ));
    for h in [0, 49] {
        assert!(
            ent.secours_ouvrir_for_actor(etab, dir.id, "direction", c.id, &demande(MDP, h))
                .await
                .is_err(),
            "{h} h"
        );
    }
    let o = ent
        .secours_ouvrir_for_actor(etab, dir.id, "direction", c.id, &demande(MDP, 1))
        .await
        .unwrap();
    assert!(
        ent.secours_ouvrir_for_actor(etab, dir.id, "direction", c.id, &demande(MDP, 1))
            .await
            .is_err_and(|e| conflit(&e)),
        "une fois"
    );
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'acces.secours'",
    )
    .bind(ailleurs)
    .bind(dir_ailleurs.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        avis, 1,
        "la direction de l'autre établissement est prévenue"
    );

    // Le code ne remplace pas le mot de passe et ne vaut pas ailleurs ; ici il sert plusieurs fois, session bornée.
    assert!(secours(&ent, etab, &c, "Autre-chose-99", &o.code)
        .await
        .is_err());
    assert!(secours(&ent, ailleurs, &c, MDP, &o.code).await.is_err());
    let session = |r: Result<LoginOutcome, EntDbError>| match r {
        Ok(LoginOutcome::Session(s)) => s,
        _ => panic!("session attendue"),
    };
    let s1 = session(secours(&ent, etab, &c, MDP, &o.code).await);
    let s2 = session(secours(&ent, etab, &c, MDP, &o.code).await);
    assert!(s1.expires_at <= o.expire_le && s2.expires_at <= o.expire_le);
    assert_eq!(
        ent.secours_ouverts_for_actor(etab, dir.id, "direction")
            .await
            .unwrap()
            .len(),
        1
    );

    // Il ne sert pas à contourner la récupération : aucun geste sur la sécurité du compte.
    assert!(ent
        .verifier_mot_de_passe_actuel(etab, c.id, MDP)
        .await
        .is_err_and(|e| conflit(&e)));
    assert!(ent
        .change_password(etab, c.id, s1.session_id, MDP, "Nouvelle-lanterne-77-x")
        .await
        .is_err_and(|e| conflit(&e)));
    assert_eq!(
        ent.confirmation_ou_repli(etab, c.id, Some(MDP)).await,
        Confirmation::Repli,
        "une alerte part quand même"
    );

    // La personne annule la récupération : l'accès et ses sessions tombent aussitôt.
    assert!(ent
        .resolve_session(&format!("Bearer {}", s1.token))
        .await
        .is_ok());
    ent.annuler_recuperation_passkey(&annuler(1)).await.unwrap();
    for s in [&s1, &s2] {
        assert!(ent
            .resolve_session(&format!("Bearer {}", s.token))
            .await
            .is_err());
    }
    assert!(secours(&ent, etab, &c, MDP, &o.code).await.is_err());
    ent.verifier_mot_de_passe_actuel(etab, c.id, MDP)
        .await
        .expect("de nouveau possible");

    // Nouvelle récupération, nouvel accès, clos par la direction.
    recuperation_en_attente(&ent, etab, c.id, &annuler(2)).await;
    let o = ent
        .secours_ouvrir_for_actor(etab, dir.id, "direction", c.id, &demande(MDP, 48))
        .await
        .unwrap();
    let s = session(secours(&ent, etab, &c, MDP, &o.code).await);
    ent.secours_clore_for_actor(etab, dir.id, "direction", c.id)
        .await
        .unwrap();
    assert!(ent
        .resolve_session(&format!("Bearer {}", s.token))
        .await
        .is_err());
    assert!(ent
        .secours_clore_for_actor(etab, dir.id, "direction", c.id)
        .await
        .is_err_and(|e| conflit(&e)));
}
