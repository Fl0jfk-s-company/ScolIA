//! Socle 28, lot MS1a : création d'un établissement par la plateforme (`ent_db::mise_en_service`).
//!
//! Les vérifications pures n'ont pas besoin de base. Les scénarios de base exigent `ENT_DATABASE_URL` (base locale ou de CI) et
//! `ENT_ENV=test` : sans, ils s'ignorent en local et **échouent en CI** (`ent_db::url_base_de_test`). Aucune donnée réelle ;
//! chaque scénario crée ses propres établissements.

use ent_db::mise_en_service::{
    uai_valide, verifier_demande, DemandeCreation, EtatContrat, PremierAdministrateur, Secteur,
    SousTraitance,
};
use ent_db::InvitationEmise;
use ent_db::PgEnt;
use sqlx::{PgPool, Row};
use uuid::Uuid;

const BASE: &str = "ms1a.test.example";

fn demande(slug: &str, uai: Option<&str>) -> DemandeCreation {
    DemandeCreation {
        slug: slug.into(),
        nom: "Collège de démonstration".into(),
        uai: uai.map(Into::into),
        secteur: Secteur::PriveSousContrat,
        degres: vec!["second".into(), "second".into()],
        fuseau: Some("Indian/Reunion".into()),
        contrat: EtatContrat::Pilote,
        offre_code: None,
        debut_le: None,
        sous_traitance: SousTraitance::EnCours,
    }
}

fn suffixe() -> String {
    Uuid::new_v4().simple().to_string()[..10].to_string()
}

/// UAI fictif unique : 7 chiffres tirés d'un UUID et une lettre.
fn uai_unique() -> String {
    let n =
        u64::from_str_radix(&Uuid::new_v4().simple().to_string()[..12], 16).unwrap() % 10_000_000;
    format!("{n:07}Z")
}

fn codes(d: &DemandeCreation) -> Vec<&'static str> {
    verifier_demande(d, "scolia.example")
        .into_iter()
        .map(|x| x.code)
        .collect()
}

async fn base() -> Option<(PgEnt, PgPool)> {
    let url = ent_db::url_base_de_test()?;
    let mut ent = PgEnt::connect(&url).await.expect("connexion");
    ent.install_mail_dry_run();
    ent.migrate().await.expect("migrations");
    let pool = PgPool::connect(&url).await.expect("pool de vérification");
    Some((ent, pool))
}

// ───────────────────────── Vérifications pures ─────────────────────────

#[test]
fn demande_valide_sans_probleme() {
    let mut d = demande("lycee-test", Some("0761234A"));
    d.fuseau = None;
    assert_eq!(codes(&d), Vec::<&str>::new());
}

#[test]
fn identifiants_refuses() {
    for (slug, code) in [
        ("ab", "slug_trop_court"),
        ("-abc", "slug_invalide"),
        ("a_bc", "slug_invalide"),
        ("www", "slug_reserve"),
        ("admin", "slug_reserve"),
        ("scolia", "slug_reserve"),
        ("paiement", "slug_reserve"),
        ("xn--abc", "slug_punycode"),
    ] {
        let d = demande(slug, None);
        assert!(
            codes(&d).contains(&code),
            "{slug} devrait donner {code}, obtenu {:?}",
            codes(&d)
        );
    }
}

#[test]
fn uai_au_bon_format() {
    assert!(uai_valide("0761234A"));
    for mauvais in [
        "",
        "076123A",
        "07612345",
        "0761234a",
        "A761234A",
        "0761234AB",
    ] {
        assert!(!uai_valide(mauvais), "{mauvais}");
    }
}

#[test]
fn tous_les_problemes_sont_listes() {
    let mut d = demande("www", Some("zz"));
    d.nom = "  ".into();
    d.degres = vec!["college".into()];
    let c = codes(&d);
    for attendu in [
        "slug_reserve",
        "nom_invalide",
        "uai_invalide",
        "degre_inconnu",
    ] {
        assert!(c.contains(&attendu), "{attendu} manquant dans {c:?}");
    }
}

#[test]
fn contrat_commercial_exige_offre_et_sous_traitance() {
    let mut d = demande("college-x", None);
    d.fuseau = None;
    d.contrat = EtatContrat::Actif;
    d.sous_traitance = SousTraitance::Absent;
    let c = codes(&d);
    assert!(
        c.contains(&"offre_manquante") && c.contains(&"sous_traitance_absente"),
        "{c:?}"
    );
    d.offre_code = Some("college_2027".into());
    // « Signé » exige un document joint que la demande ne porte pas encore : refusé avant la contrainte de base.
    d.sous_traitance = SousTraitance::Signe;
    assert!(codes(&d).contains(&"sous_traitance_signe_sans_document"));
    d.sous_traitance = SousTraitance::EnCours;
    assert!(codes(&d).is_empty());
    d.offre_code = Some("Offre Majuscule".into());
    assert!(codes(&d).contains(&"offre_invalide"));
}

#[test]
fn pilote_sans_sous_traitance_reste_possible() {
    let mut d = demande("college-y", None);
    d.fuseau = None;
    d.sous_traitance = SousTraitance::Absent;
    assert!(codes(&d).is_empty());
}

#[test]
fn domaine_de_base_invalide() {
    let d = demande("college-z", None);
    assert!(verifier_demande(&d, "pas un domaine")
        .iter()
        .any(|x| x.code == "domaine_base_invalide"));
}

#[test]
fn secteur_et_contrat_ont_des_codes_stables() {
    for s in [
        Secteur::Public,
        Secteur::PriveSousContrat,
        Secteur::PriveHorsContrat,
    ] {
        assert_eq!(Secteur::parse(s.code()), Some(s));
    }
    assert_eq!(Secteur::parse("autre"), None);
    assert_eq!(EtatContrat::Pilote.code(), "pilote");
    assert_eq!(SousTraitance::EnCours.code(), "en_cours");
}

// ───────────────────────── Base ─────────────────────────

#[tokio::test]
async fn creation_complete_en_une_transaction() {
    let Some((ent, pool)) = base().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let slug = format!("ms1a-{}", suffixe());
    let uai = uai_unique();
    let d = demande(&slug, Some(&uai));
    let prep = ent.preparer_creation_etablissement(&d, BASE).await.unwrap();
    assert!(prep.prete(), "{:?}", prep.problemes);
    assert_eq!(
        prep.domaine.as_deref(),
        Some(format!("{slug}.{BASE}").as_str())
    );

    let info = ent.creer_etablissement_complet(&d, BASE).await.unwrap();
    assert_eq!(info.slug, slug);

    let dom: String = sqlx::query_scalar(
        "SELECT domaine FROM ent_etablissement_domaine WHERE etablissement_id = $1",
    )
    .bind(info.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dom, format!("{slug}.{BASE}"));
    let fuseau: String = sqlx::query_scalar(
        "SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1",
    )
    .bind(info.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(fuseau, "Indian/Reunion");
    let ligne = sqlx::query(
        "SELECT secteur, uai, degres FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(info.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ligne.get::<String, _>("secteur"), "prive_sous_contrat");
    assert_eq!(
        ligne.get::<Option<String>, _>("uai").as_deref(),
        Some(uai.as_str())
    );
    assert_eq!(
        ligne.get::<Vec<String>, _>("degres"),
        vec!["second".to_string()],
        "degrés dédoublonnés"
    );
    let contrat = sqlx::query("SELECT etat, sous_traitance_etat FROM plt_etablissement_contrat WHERE etablissement_id = $1")
        .bind(info.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(contrat.get::<String, _>("etat"), "pilote");
    assert_eq!(contrat.get::<String, _>("sous_traitance_etat"), "en_cours");
    let sante: bool = sqlx::query_scalar("SELECT actif FROM ent_module_etablissement WHERE etablissement_id = $1 AND module = 'sante'")
        .bind(info.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!sante, "le module santé est fermé à la création (A7)");
    assert!(!ent.module_sante_actif(info.id).await.unwrap());
    let comptes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_membership WHERE etablissement_id = $1")
            .bind(info.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(comptes, 0, "aucun compte n'est créé");
}

#[tokio::test]
async fn conflits_et_refus_sans_effet_de_bord() {
    let Some((ent, pool)) = base().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let slug = format!("ms1a-{}", suffixe());
    let uai = uai_unique();
    let d = demande(&slug, Some(&uai));
    ent.creer_etablissement_complet(&d, BASE).await.unwrap();

    let prep = ent.preparer_creation_etablissement(&d, BASE).await.unwrap();
    let c: Vec<_> = prep.problemes.iter().map(|x| x.code).collect();
    assert!(
        c.contains(&"slug_pris") && c.contains(&"domaine_pris"),
        "{c:?}"
    );
    assert!(ent.creer_etablissement_complet(&d, BASE).await.is_err());

    // UAI déjà pris avec un autre identifiant.
    let autre = demande(&format!("ms1a-{}", suffixe()), Some(&uai));
    let prep = ent
        .preparer_creation_etablissement(&autre, BASE)
        .await
        .unwrap();
    assert!(
        prep.problemes.iter().any(|x| x.code == "uai_pris"),
        "{:?}",
        prep.problemes
    );
    assert!(ent.creer_etablissement_complet(&autre, BASE).await.is_err());

    // Identifiant réservé : refus, rien d'écrit.
    assert!(ent
        .creer_etablissement_complet(&demande("support", None), BASE)
        .await
        .is_err());
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_etablissement WHERE slug = 'support'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(n, 0);

    // Fuseau inconnu de PostgreSQL : la transaction échoue en entier.
    let slug_f = format!("ms1a-{}", suffixe());
    let mut mauvais = demande(&slug_f, None);
    mauvais.fuseau = Some("Mars/Olympus".into());
    assert!(ent
        .creer_etablissement_complet(&mauvais, BASE)
        .await
        .is_err());
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_etablissement WHERE slug = $1")
        .bind(&slug_f)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "tout ou rien");
}

#[tokio::test]
async fn contrat_jamais_supprime_ni_rouvert() {
    let Some((ent, pool)) = base().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let slug = format!("ms1a-{}", suffixe());
    let info = ent
        .creer_etablissement_complet(&demande(&slug, None), BASE)
        .await
        .unwrap();
    assert!(
        sqlx::query("DELETE FROM plt_etablissement_contrat WHERE etablissement_id = $1")
            .bind(info.id)
            .execute(&pool)
            .await
            .is_err()
    );
    sqlx::query(
        "UPDATE plt_etablissement_contrat SET etat = 'termine' WHERE etablissement_id = $1",
    )
    .bind(info.id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(sqlx::query("UPDATE plt_etablissement_contrat SET etat = 'actif', offre_code = 'x' WHERE etablissement_id = $1")
        .bind(info.id)
        .execute(&pool)
        .await
        .is_err());
    // Un opérateur actif a signé la confidentialité.
    let u = compte(&pool).await;
    assert!(sqlx::query(
        "INSERT INTO plt_operateur (user_id, role, actif) VALUES ($1, 'operateur', true)"
    )
    .bind(u)
    .execute(&pool)
    .await
    .is_err());
    sqlx::query("INSERT INTO plt_operateur (user_id, role, actif, confidentialite_signee_le) VALUES ($1, 'support', true, now())")
        .bind(u)
        .execute(&pool)
        .await
        .unwrap();
}

// ───────────────────────── MS1b : premier administrateur ─────────────────────────

async fn compte(pool: &PgPool) -> Uuid {
    let u = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash) VALUES ($1, $2, 'x')")
        .bind(u)
        .bind(format!("op-{}@exemple.test", suffixe()))
        .execute(pool)
        .await
        .unwrap();
    u
}

async fn operateur(pool: &PgPool, role: &str, actif: bool) -> Uuid {
    let u = compte(pool).await;
    sqlx::query(
        "INSERT INTO plt_operateur (user_id, role, actif, confidentialite_signee_le) VALUES ($1, $2, $3, now())",
    )
    .bind(u)
    .bind(role)
    .bind(actif)
    .execute(pool)
    .await
    .unwrap();
    u
}

fn admin(email: &str) -> PremierAdministrateur {
    PremierAdministrateur {
        nom: "Durand".into(),
        prenom: Some("Claire".into()),
        email: email.into(),
    }
}

#[tokio::test]
async fn premier_admin_invitation_renvoi_et_remplacement() {
    let Some((ent, pool)) = base().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let slug = format!("ms1b-{}", suffixe());
    let info = ent
        .creer_etablissement_complet(&demande(&slug, None), BASE)
        .await
        .unwrap();
    let url = format!("https://{slug}.{BASE}");
    let op = operateur(&pool, "operateur", true).await;
    let adresse = format!("direction-{}@exemple.test", suffixe());

    // Un support, un opérateur désactivé ou inconnu ne peuvent pas inviter.
    let support = operateur(&pool, "support", true).await;
    let ancien = operateur(&pool, "operateur", false).await;
    for u in [support, ancien, compte(&pool).await] {
        let r = ent
            .inviter_premier_administrateur(info.id, u, &admin(&adresse), &url)
            .await;
        assert!(matches!(r, Err(ent_db::EntDbError::Forbidden)), "{r:?}");
    }
    // Une adresse invalide et une URL vide sont refusées avant toute écriture.
    assert!(ent
        .inviter_premier_administrateur(info.id, op, &admin("pas une adresse"), &url)
        .await
        .is_err());
    assert!(ent
        .inviter_premier_administrateur(info.id, op, &admin(&adresse), "  ")
        .await
        .is_err());
    let agents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_agent WHERE etablissement_id = $1")
            .bind(info.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(agents, 0, "aucun refus n'écrit quoi que ce soit");

    // Première invitation : la fiche, l'agent et l'invitation sont créés ensemble.
    let r = ent
        .inviter_premier_administrateur(info.id, op, &admin(&adresse), &url)
        .await
        .unwrap();
    assert!(matches!(r, InvitationEmise::Email(_)));
    let (agent, profil, email, par): (Uuid, String, String, Uuid) = sqlx::query_as(
        "SELECT agent_id, profil_base, email_cible, cree_par_user_id FROM ent_agent_invitation
          WHERE etablissement_id = $1 AND annulee_le IS NULL AND utilisee_le IS NULL",
    )
    .bind(info.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (profil.as_str(), email.as_str(), par),
        ("admin", adresse.as_str(), op)
    );

    // Renvoi avec une autre adresse : même fiche, l'ancien lien est annulé, un seul lien reste valable.
    let nouvelle = format!("autre-{}@exemple.test", suffixe());
    ent.inviter_premier_administrateur(info.id, op, &admin(&nouvelle), &url)
        .await
        .unwrap();
    let valides: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT agent_id, email_cible FROM ent_agent_invitation
          WHERE etablissement_id = $1 AND annulee_le IS NULL AND utilisee_le IS NULL",
    )
    .bind(info.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(valides, vec![(agent, nouvelle)]);
    let annulees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_agent_invitation WHERE etablissement_id = $1 AND annulee_le IS NOT NULL",
    )
    .bind(info.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(annulees, 1);
    let agents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_agent WHERE etablissement_id = $1")
            .bind(info.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(agents, 1, "une seule fiche d'agent, jamais de doublon");
    // L'opérateur n'a aucun rôle dans l'établissement.
    let roles: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(info.id)
    .bind(op)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(roles, 0);
}

#[tokio::test]
async fn premier_admin_refuse_si_un_administrateur_existe() {
    let Some((ent, pool)) = base().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let slug = format!("ms1b-{}", suffixe());
    let info = ent
        .creer_etablissement_complet(&demande(&slug, None), BASE)
        .await
        .unwrap();
    let url = format!("https://{slug}.{BASE}");
    let op = operateur(&pool, "operateur", true).await;
    let u = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash) VALUES ($1, $2, 'x')")
        .bind(u)
        .bind(format!("adm-{}@exemple.test", suffixe()))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, 'admin')",
    )
    .bind(u)
    .bind(info.id)
    .execute(&pool)
    .await
    .unwrap();
    let r = ent
        .inviter_premier_administrateur(
            info.id,
            op,
            &admin(&format!("x-{}@exemple.test", suffixe())),
            &url,
        )
        .await;
    assert!(r.is_err(), "un administrateur existe déjà");
    let invitations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_agent_invitation WHERE etablissement_id = $1")
            .bind(info.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(invitations, 0);
}
