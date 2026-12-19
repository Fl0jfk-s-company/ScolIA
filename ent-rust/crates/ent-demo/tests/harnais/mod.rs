//! Harnais des parcours de démo : base jetable, chargement par `seed_demo`, routeur réel, connexion par rôle.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

/// Ce que l'écran doit rendre pour que le parcours soit jouable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attendu {
    /// 200 et au moins une donnée (liste non vide, ou objet non vide) : le palier du chargeur est versé.
    Plein,
    /// 200 sans erreur d'accès ni 5xx, vide toléré : le palier du chargeur n'est pas encore versé.
    Accessible,
    /// Refus côté serveur (401, 403 ou 404) : les « pièges voulus » de la démo (un élève ne voit jamais la santé, un
    /// professeur ne voit que ses classes, …). Un 200 ici est une fuite de droits.
    Refuse,
}

/// Contrôle de contenu sur la réponse d'un écran (le jeu permet de calculer l'attendu).
pub type Verif = fn(&Value, &ent_demo::Jeu) -> Result<(), String>;

/// Les rôles de `SCENARIOS_DEMO.md` (comptes du jeu, courriels lus dans `00_hooks_demo.json` et `14_comptes.csv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Direction,
    Cpe,
    /// Professeur principal de 3B (la classe de Tom).
    Prof,
    /// Professeur principal de 6A : ne doit pas voir les élèves de 3B.
    ProfAutreClasse,
    Secretariat,
    FamilleTom,
    /// Parents séparés, deux enfants (Alix 6A, Noé 4C).
    FamilleDelacroix,
    /// Fratrie de trois enfants (5e, 3e, 2nde) : « mes autres comptes ».
    FamilleMarchetti,
    EleveTom,
    Comptable,
    Gestionnaire,
    Infirmiere,
    Cdi,
    Admin,
    Dpo,
}

pub struct Ecran {
    pub role: Role,
    /// `{tom}`, `{alix}`, … sont remplacés par l'identifiant ENT de l'élève persona (`00_hooks_demo.json`).
    pub chemin: &'static str,
    pub attendu: Attendu,
    pub scenario: &'static str,
    pub verif: Option<Verif>,
}

impl Ecran {
    pub fn new(role: Role, chemin: &'static str, attendu: Attendu, scenario: &'static str) -> Self {
        Self {
            role,
            chemin,
            attendu,
            scenario,
            verif: None,
        }
    }

    /// Ajoute un contrôle de contenu (la réponse est déjà 200 et non vide si `Plein`).
    pub fn verifie(mut self, v: Verif) -> Self {
        self.verif = Some(v);
        self
    }
}

/// Racine du crate : variable d'exécution de nextest d'abord (archives relogées), puis celle de la compilation.
fn racine_crate() -> PathBuf {
    std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok()
        .filter(|p| p.join("tests/donnees_parcours").is_dir())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

/// Binaire `seed_demo` : variables d'exécution de nextest (archives relogées) d'abord, puis celle de cargo.
fn binaire_seed_demo() -> PathBuf {
    std::env::vars()
        .find(|(k, _)| {
            (k.starts_with("NEXTEST_BIN_EXE_") || k.starts_with("CARGO_BIN_EXE_"))
                && k.contains("seed_demo")
        })
        .map(|(_, v)| PathBuf::from(v))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_seed_demo")))
}

fn dossier_jeu() -> PathBuf {
    std::env::var("ENT_DEMO_DONNEES")
        .map(PathBuf::from)
        .unwrap_or_else(|_| racine_crate().join("tests/donnees_parcours"))
}

/// Courriel de chaque rôle, d'après le jeu.
fn courriels(jeu: &ent_demo::Jeu, hooks: &Value) -> BTreeMap<Role, String> {
    let perso = |k: &str| {
        hooks["comptes_personnel"][k]["courriel"]
            .as_str()
            .unwrap_or_else(|| panic!("00_hooks_demo.json : compte « {k} » absent"))
            .to_string()
    };
    let tom = &hooks["personas_eleves"]["tom"];
    let tom_id = tom["eleve_id"].as_str().expect("Tom");
    let compte_eleve = jeu.tables["14_comptes"]
        .lignes
        .iter()
        .find(|l| l[3] == "eleve" && l[4] == tom_id)
        .map(|l| l[1].clone())
        .expect("compte élève de Tom");
    let pp = |classe: &str| {
        hooks["professeurs_principaux"][classe]["courriel"]
            .as_str()
            .unwrap_or_else(|| panic!("professeur principal de {classe}"))
            .to_string()
    };
    let parent = |p: &str| {
        hooks["personas_eleves"][p]["responsables"][0]["courriel"]
            .as_str()
            .unwrap_or_else(|| panic!("parent de {p}"))
            .to_string()
    };
    BTreeMap::from([
        (Role::Direction, perso("direction")),
        (Role::Cpe, perso("cpe1")),
        (Role::Prof, pp("3B")),
        (Role::ProfAutreClasse, pp("6A")),
        (Role::Secretariat, perso("scolarite")),
        (Role::FamilleTom, parent("tom")),
        (Role::FamilleDelacroix, parent("alix")),
        (Role::FamilleMarchetti, parent("fa1")),
        (Role::EleveTom, compte_eleve),
        (Role::Comptable, perso("comptable")),
        (Role::Gestionnaire, perso("gestionnaire")),
        (Role::Infirmiere, perso("infirmiere")),
        (Role::Cdi, perso("cdi")),
        (Role::Admin, perso("admin")),
        (Role::Dpo, perso("dpo")),
    ])
}

pub struct Rep {
    pub statut: StatusCode,
    pub texte: String,
    pub json: Value,
}

pub struct Appli {
    pub r: axum::Router,
}

impl Appli {
    pub async fn appel(
        &self,
        m: &str,
        chemin: &str,
        jeton: Option<&str>,
        corps: Option<&Value>,
    ) -> Rep {
        let mut b = Request::builder().method(m).uri(chemin);
        if let Some(j) = jeton {
            b = b.header("authorization", format!("Bearer {j}"));
        }
        let body = match corps {
            Some(c) => {
                b = b.header("content-type", "application/json");
                Body::from(c.to_string())
            }
            None => Body::empty(),
        };
        let res = self
            .r
            .clone()
            .oneshot(b.body(body).expect("requête"))
            .await
            .expect("routeur infaillible");
        let statut = res.status();
        let octets = res.into_body().collect().await.expect("corps").to_bytes();
        Rep {
            statut,
            texte: String::from_utf8_lossy(&octets).into_owned(),
            json: serde_json::from_slice(&octets).unwrap_or(Value::Null),
        }
    }
}

/// Vrai si la réponse contient au moins une donnée.
fn est_plein(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => {
            // Enveloppes courantes `{ "items": [] }`, `{ "total": 0 }`.
            !o.is_empty()
                && o.values().any(|x| match x {
                    Value::Array(a) => !a.is_empty(),
                    Value::Null => false,
                    Value::Number(n) => n.as_i64() != Some(0),
                    Value::String(s) => !s.is_empty(),
                    Value::Bool(_) => true,
                    Value::Object(m) => !m.is_empty(),
                })
        }
        _ => true,
    }
}

/// Base jetable sur le serveur local de `ENT_DATABASE_URL` : jamais autre chose qu'un PostgreSQL local.
struct BaseJetable {
    admin: sqlx::PgPool,
    nom: String,
    pub url: String,
}

impl BaseJetable {
    async fn creer(url_serveur: &str) -> Self {
        ent_db::assert_local_postgres_url(url_serveur)
            .unwrap_or_else(|e| panic!("base de test locale uniquement : {e}"));
        // Le nom contient « test » : mêmes gardes que les autres suites.
        let nom = format!(
            "parcours_demo_test_{}",
            &Uuid::new_v4().simple().to_string()[..8]
        );
        let admin = sqlx::PgPool::connect(url_serveur)
            .await
            .expect("connexion au serveur de test");
        sqlx::query(&format!("CREATE DATABASE {nom}"))
            .execute(&admin)
            .await
            .expect("CREATE DATABASE");
        let mut u = url::Url::parse(url_serveur).expect("URL de base");
        u.set_path(&format!("/{nom}"));
        Self {
            admin,
            nom,
            url: u.to_string(),
        }
    }

    async fn supprimer(self) {
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.nom
        ))
        .execute(&self.admin)
        .await;
    }
}

/// Charge le jeu avec le binaire `seed_demo` (donc avec TOUS ses paliers, y compris ceux versés plus tard).
fn charger(dossier: &Path, url: &str) {
    let debut = std::time::Instant::now();
    let sortie = Command::new(binaire_seed_demo())
        .arg("--charger")
        .arg(dossier)
        .arg("--base")
        .arg(url)
        .env("ENT_ENV", "test")
        .env_remove("SCOLA_ENV")
        .output()
        .expect("lancement de seed_demo");
    eprintln!(
        "seed_demo : {:?}\n{}",
        debut.elapsed(),
        String::from_utf8_lossy(&sortie.stdout)
    );
    assert!(
        sortie.status.success(),
        "seed_demo a échoué ({}) : {}",
        sortie.status,
        String::from_utf8_lossy(&sortie.stderr)
    );
}

pub fn executer(ecrans: Vec<Ecran>) {
    let Some(url_serveur) = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        eprintln!("SKIP : ENT_DATABASE_URL absent");
        return;
    };
    let dossier = dossier_jeu();
    let jeu =
        ent_demo::Jeu::lire(&dossier).unwrap_or_else(|e| panic!("jeu {} : {e}", dossier.display()));
    assert!(
        ent_demo::controler(&jeu).is_empty(),
        "jeu incohérent : lancer `seed_demo --verifier`"
    );
    let hooks: Value = serde_json::from_str(
        &std::fs::read_to_string(dossier.join("00_hooks_demo.json")).expect("hooks"),
    )
    .expect("hooks JSON");
    let mdp = hooks["mot_de_passe_unique"]
        .as_str()
        .expect("mot de passe du jeu")
        .to_string();
    let etab: Uuid = hooks["etablissement_id"]
        .as_str()
        .expect("établissement")
        .parse()
        .expect("UUID");
    let emails = courriels(&jeu, &hooks);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("runtime");
    let ecarts = rt.block_on(async {
        let base = BaseJetable::creer(&url_serveur).await;
        let url = base.url.clone();
        // `charger` est bloquant (processus fils) : hors du runtime async pour ne pas figer ses fils.
        let (d, u) = (dossier.clone(), url.clone());
        tokio::task::spawn_blocking(move || charger(&d, &u))
            .await
            .expect("chargement");
        std::env::set_var("ENT_DATABASE_URL", &url);
        std::env::set_var("ENT_MAIL_DRY_RUN", "1");
        let (state, _bind) = ent_api::boot_from_env()
            .await
            .unwrap_or_else(|e| panic!("démarrage ent-api : {e}"));
        let app = Appli {
            r: ent_api::app(state),
        };
        let ecarts = jouer(&app, &ecrans, &emails, &hooks, &mdp, etab, &jeu).await;
        base.supprimer().await;
        ecarts
    });
    assert!(
        ecarts.is_empty(),
        "{} écart(s) de parcours :\n{}",
        ecarts.len(),
        ecarts.join("\n")
    );
}

async fn jouer(
    app: &Appli,
    ecrans: &[Ecran],
    emails: &BTreeMap<Role, String>,
    hooks: &Value,
    mdp: &str,
    etab: Uuid,
    jeu: &ent_demo::Jeu,
) -> Vec<String> {
    let mut ecarts = Vec::new();
    let mut jetons: BTreeMap<Role, String> = BTreeMap::new();
    for (role, email) in emails {
        let l = app
            .appel(
                "POST",
                "/auth/login",
                None,
                Some(
                    &serde_json::json!({"email": email, "password": mdp, "etablissement_id": etab}),
                ),
            )
            .await;
        match (l.statut, l.json["token"].as_str()) {
            (StatusCode::OK, Some(t)) => {
                jetons.insert(*role, t.to_string());
            }
            _ => ecarts.push(format!(
                "connexion {role:?} ({email}) : {} {}",
                l.statut,
                abrege(&l.texte)
            )),
        }
    }
    // Identifiants ENT des élèves personas (le chargeur ne reprend pas les identifiants du jeu) : recherche par nom
    // de famille puis égalité sur « prénom nom ».
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    if let Some(j) = jetons.get(&Role::Direction) {
        for (cle, p) in hooks["personas_eleves"].as_object().into_iter().flatten() {
            let nom = p["nom"].as_str().unwrap_or_default();
            let famille = nom.split_once(' ').map_or(nom, |(_, f)| f);
            let r = app
                .appel("GET", &format!("/eleves/search?q={famille}"), Some(j), None)
                .await;
            let trouve = r.json.as_array().into_iter().flatten().find(|e| {
                format!(
                    "{} {}",
                    e["prenom"].as_str().unwrap_or_default(),
                    e["nom"].as_str().unwrap_or_default()
                ) == nom
            });
            match trouve.and_then(|e| e["id"].as_str()) {
                Some(id) => {
                    ids.insert(cle.clone(), id.to_string());
                }
                None => ecarts.push(format!(
                    "persona « {cle} » ({nom}) introuvable par /eleves/search"
                )),
            }
        }
    }
    for e in ecrans {
        let Some(j) = jetons.get(&e.role) else {
            ecarts.push(format!(
                "[{}] {:?} {} : non joué (connexion impossible)",
                e.scenario, e.role, e.chemin
            ));
            continue;
        };
        let mut chemin = e.chemin.to_string();
        for (cle, id) in &ids {
            chemin = chemin.replace(&format!("{{{cle}}}"), id);
        }
        let r = app.appel("GET", &chemin, Some(j), None).await;
        let mauvais = match e.attendu {
            // « motif requis » (socle 27) : hors périmètre, l'accès n'est servi qu'avec un motif tracé ; rien n'est rendu.
            Attendu::Refuse => (!(matches!(
                r.statut,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
            ) || (r.statut == StatusCode::CONFLICT
                && r.texte.contains("\"motif_requis\""))))
            .then(|| format!("accès accordé à tort ({}) : {}", r.statut, abrege(&r.texte))),
            _ if !r.statut.is_success() => Some(format!("{} {}", r.statut, abrege(&r.texte))),
            Attendu::Plein if !est_plein(&r.json) => {
                Some(format!("réponse vide : {}", abrege(&r.texte)))
            }
            _ => e.verif.and_then(|v| v(&r.json, jeu).err()),
        };
        if let Some(m) = mauvais {
            ecarts.push(format!(
                "[{}] {:?} GET {} ({:?}) : {m}",
                e.scenario, e.role, e.chemin, e.attendu
            ));
        }
    }
    ecarts
}

fn abrege(s: &str) -> String {
    let t: String = s.chars().take(160).collect();
    t.replace('\n', " ")
}
