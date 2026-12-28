//! R-RG22 : une **vraie** sauvegarde (`pg_dump`), des effacements, une **vraie** restauration (`restauration-postgres.sh`), puis le
//! rejeu par l'outil d'exploitation. Rien de ce qui a été effacé ne revient, et l'ENT reste fermé tant que ce n'est pas refait.
//!
//! Bases jetables sur le serveur local ; sauté, en le disant, sans `ENT_DATABASE_URL` ni outils PostgreSQL à la version du serveur.

#![cfg(feature = "labo")]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ent_api::{app, AppState};
use ent_db::conservation_socles::ExecuteurSocles;
use ent_db::PgEnt;
use sqlx::PgPool;
use std::path::Path;
use std::process::{Command, Output};
use tower::ServiceExt;
use uuid::Uuid;

fn avec_base(url: &str, nom: &str) -> String {
    let (avant, params) = url
        .split_once('?')
        .map_or((url, String::new()), |(a, p)| (a, format!("?{p}")));
    let racine = avant.rsplit_once('/').expect("URL de base").0;
    format!("{racine}/{nom}{params}")
}

/// Exécute sans les gardes « ajout seul » : l'essai pose un passé que l'application mettrait des années à produire.
async fn sans_garde(pool: &PgPool, ordres: &[(&str, &[Uuid])]) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    for (sql, ids) in ordres {
        let mut q = sqlx::query(sql);
        for i in *ids {
            q = q.bind(i);
        }
        q.execute(&mut *tx)
            .await
            .unwrap_or_else(|e| panic!("{e} : {sql}"));
    }
    tx.commit().await.unwrap();
}

struct Traces {
    etab: Uuid,
    eleve: Uuid,
    photo: Uuid,
    compte: Uuid,
    parti: Uuid,
}

impl Traces {
    /// (nom de l'élève effacé, photo encore là, adresse du compte, rattachements de l'établissement parti)
    async fn lire(&self, pool: &PgPool) -> (String, bool, String, i64) {
        sqlx::query_as(
            "SELECT (SELECT nom FROM ent_eleve WHERE id = $1), (SELECT photo_key IS NOT NULL FROM ent_eleve WHERE id = $2),
                    (SELECT email FROM ent_user WHERE id = $3), (SELECT count(*) FROM ent_membership WHERE etablissement_id = $4)",
        )
        .bind(self.eleve)
        .bind(self.photo)
        .bind(self.compte)
        .bind(self.parti)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn verifier_effaces(&self, pool: &PgPool, quand: &str) {
        let (nom, photo, adresse, reste) = self.lire(pool).await;
        assert_eq!(
            (nom.as_str(), photo, reste),
            ("Ancien élève", false, 0),
            "{quand}"
        );
        assert!(adresse.ends_with("@anonyme.invalid"), "{quand}");
    }
}

/// Chemin du binaire : variable d'exécution de nextest (archive relogée en CI) d'abord, puis celle de cargo.
fn binaire() -> std::path::PathBuf {
    std::env::var_os("NEXTEST_BIN_EXE_ent-api")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ent-api").into())
}

fn outil(url: &str, stockage: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(binaire())
        .args(args)
        .env("ENT_ADMIN_DATABASE_URL", url)
        .env("ENT_OBJECT_DIR", stockage)
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), texte(&o))
}

fn texte(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

async fn restaurer(admin: &PgPool, url: &str, sauvegarde: &Path, nom: &str) -> PgPool {
    sqlx::query(&format!("CREATE DATABASE {nom}"))
        .execute(admin)
        .await
        .unwrap();
    let o = Command::new("bash")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/restauration-postgres.sh"
        ))
        .arg("--depuis")
        .arg(sauvegarde)
        .args(["--base", nom])
        .env("DATABASE_URL", url)
        .env("CONFIRM_RESTORE", "oui")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", texte(&o));
    PgPool::connect(&avec_base(url, nom)).await.unwrap()
}

/// Donne la base à un rôle ordinaire du même nom et rend son adresse de connexion.
async fn role_ordinaire(admin: &PgPool, base: &PgPool, url: &str, nom: &str) -> String {
    let secret = Uuid::new_v4().simple().to_string();
    sqlx::query(&format!(
        "CREATE ROLE {nom} LOGIN NOSUPERUSER PASSWORD '{secret}'"
    ))
    .execute(admin)
    .await
    .unwrap();
    sqlx::query(&format!("ALTER DATABASE {nom} OWNER TO {nom}"))
        .execute(admin)
        .await
        .unwrap();
    let ordres: Vec<String> = sqlx::query_scalar(
        "SELECT format('ALTER SCHEMA public OWNER TO %I', $1)
         UNION ALL
         SELECT format('ALTER TABLE %s OWNER TO %I', c.oid::regclass, $1) FROM pg_class c
          WHERE c.relnamespace = 'public'::regnamespace AND c.relkind IN ('r', 'p', 'v', 'm')
            AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid AND d.deptype = 'e')
         UNION ALL
         SELECT format('ALTER ROUTINE %s OWNER TO %I', p.oid::regprocedure, $1) FROM pg_proc p
          WHERE p.pronamespace = 'public'::regnamespace AND p.prokind IN ('f', 'p')
            AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_proc'::regclass AND d.objid = p.oid AND d.deptype = 'e')",
    )
    .bind(nom)
    .fetch_all(base)
    .await
    .unwrap();
    for o in ordres {
        sqlx::query(&o)
            .execute(base)
            .await
            .unwrap_or_else(|e| panic!("{e} : {o}"));
    }
    let (schema, reste) = url.split_once("://").expect("URL de base");
    let hote = reste.rsplit_once('@').map_or(reste, |(_, h)| h);
    avec_base(&format!("{schema}://{nom}:{secret}@{hote}"), nom)
}

async fn statut(app: &axum::Router, jeton: &str) -> StatusCode {
    let r = Request::builder()
        .uri("/rgpd/conservation")
        .header("authorization", format!("Bearer {jeton}"))
        .body(Body::empty())
        .unwrap();
    app.clone().oneshot(r).await.unwrap().status()
}

/// Un ENT qui démarre sur `base` avec ce stockage : la vérification réussit-elle, et que répond-il à la direction ?
async fn demarrer(
    base: &str,
    stockage: Option<&Path>,
    jeton: &str,
) -> (Result<bool, String>, StatusCode) {
    // Sans stockage : configuration S3 incomplète, donc illisible.
    match stockage {
        Some(d) => std::env::set_var("ENT_OBJECT_DIR", d),
        None => std::env::set_var("ENT_OBJECT_BACKEND", "s3"),
    }
    let etat = AppState::nouveau(PgEnt::connect(base).await.unwrap());
    std::env::remove_var("ENT_OBJECT_BACKEND");
    let vu = etat
        .ent
        .rejeu_verifier_au_demarrage()
        .await
        .map_err(|e| e.to_string());
    // L'état d'ouverture est gardé dix secondes.
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    let s = statut(&app(etat), jeton).await;
    (vu, s)
}

async fn adresse(pool: &PgPool, compte: Uuid) -> String {
    sqlx::query_scalar("SELECT email FROM ent_user WHERE id = $1")
        .bind(compte)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn restauration_sans_retour_des_donnees_effacees() {
    let Some(url) = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        return eprintln!("skip restauration : ENT_DATABASE_URL");
    };
    let admin = PgPool::connect(&url).await.unwrap();
    let serveur: i32 =
        sqlx::query_scalar("SELECT current_setting('server_version_num')::int / 10000")
            .fetch_one(&admin)
            .await
            .unwrap();
    let client = Command::new("pg_dump")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .nth(2)?
                .split('.')
                .next()?
                .parse::<i32>()
                .ok()
        });
    if client.is_none_or(|c| c < serveur) {
        return eprintln!("skip restauration : pg_dump {client:?} pour un serveur {serveur}");
    }
    let suffixe = Uuid::new_v4().simple().to_string()[..8].to_string();
    let noms =
        ["origine", "restauree", "restauree_bis"].map(|n| format!("ent_rejeu_{n}_{suffixe}"));
    let dossier = std::env::temp_dir().join(format!("ent-rejeu-{suffixe}"));
    let stockage = dossier.join("stockage");
    std::fs::create_dir_all(&stockage).unwrap();
    // Seul essai de ce binaire : aucun autre fil ne lit l'environnement.
    std::env::set_var("ENT_OBJECT_DIR", &stockage);

    let u = url.clone();
    let (n, d) = (noms.clone(), dossier.clone());
    let a = admin.clone();
    // Dans une tâche : les bases jetables sont supprimées même si l'essai échoue.
    let fait = tokio::spawn(async move { jouer(&a, &u, &n, &d, &stockage).await }).await;
    for nom in &noms {
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS {nom} WITH (FORCE)"))
            .execute(&admin)
            .await;
        let _ = sqlx::query(&format!("DROP ROLE IF EXISTS {nom}"))
            .execute(&admin)
            .await;
    }
    let _ = std::fs::remove_dir_all(&dossier);
    if let Err(e) = fait {
        std::panic::resume_unwind(e.into_panic());
    }
}

async fn jouer(admin: &PgPool, url: &str, noms: &[String; 3], dossier: &Path, stockage: &Path) {
    // 1. Un ENT en service : un ancien élève, une photo, un compte oublié, un établissement qui s'en va.
    sqlx::query(&format!("CREATE DATABASE {}", noms[0]))
        .execute(admin)
        .await
        .unwrap();
    let origine = avec_base(url, &noms[0]);
    let ent = PgEnt::connect(&origine).await.unwrap();
    ent.migrate().await.unwrap();
    let pool = PgPool::connect(&origine).await.unwrap();
    let cast = ent.seed_labo_cast().await.unwrap();
    let voisin = ent.seed_labo_cast().await.unwrap();
    let t = Traces {
        etab: cast.etablissement_id,
        eleve: Uuid::new_v4(),
        photo: cast.eleve_lea_id,
        compte: Uuid::new_v4(),
        parti: voisin.etablissement_id,
    };
    assert_ne!(t.etab, t.parti);
    let (lot, objet, fin, effacement) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let dir = voisin.direction.user_id;
    sans_garde(&pool, &[
        ("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe) VALUES ($1, $2, 'Zola', 'Ancien', 'sorti', '3C')", &[t.eleve, t.etab]),
        ("INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree, date_sortie, motif_sortie, source, cloture_le)
          VALUES (gen_random_uuid(), $2, $1, '2002-09-01', 'premiere_inscription', '2006-07-04', 'fin_de_cycle', 'reprise', now())", &[t.eleve, t.etab]),
        ("UPDATE ent_eleve SET photo_key = 'essai' WHERE id = $1", &[t.photo]),
        // Une vraie ligne photo : sa garde n'en admet la suppression que pour l'effacement désigné, au rejeu aussi.
        ("INSERT INTO ent_eleve_photo (id, etablissement_id, eleve_id, object_key, mime, taille_octets, source)
          VALUES (gen_random_uuid(), $2, $1, $2::text || '/trombi/' || $1::text || '/essai', 'image/jpeg', 1, 'etablissement')", &[t.photo, t.etab]),
        ("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
          VALUES ($1, 'zola-' || $1 || '@exemple.test', '!', 'Zola', now() - interval '4 years', now() - interval '4 years')", &[t.compte]),
        ("INSERT INTO ent_compte_inactivite (user_id, prevenu_le) VALUES ($1, now() - interval '40 days')", &[t.compte]),
        ("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, 'parti-' || substr($1::text, 1, 8), 'Lycée parti')
          ON CONFLICT (id) DO NOTHING", &[t.parti]),
        ("INSERT INTO cons_fin_contrat (id, etablissement_id, contrat_termine_le, suppression_prevue_le, cree_par_compte_id)
          VALUES ($1, $2, public.ent_aujourdhui() - 10, public.ent_aujourdhui() - 1, $3)", &[fin, t.parti, dir]),
    ]).await;

    // Un compte dont l'anonymisation sera notée au journal, mais jamais validée.
    let jamais = Uuid::new_v4();
    sans_garde(&pool, &[("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
          VALUES ($1, 'zola-' || $1 || '@exemple.test', '!', 'Zola', now() - interval '4 years', now() - interval '4 years')", &[jamais])]).await;

    // Le bon stockage reçoit un témoin. Un autre, vide, n'est pas « rien à rejouer » : il ferme, même vérifié à l'instant.
    let jeton = &cast.direction.token;
    assert_eq!(
        demarrer(&origine, Some(stockage), jeton).await,
        (Ok(false), StatusCode::OK)
    );
    let vide = dossier.join("stockage-vide");
    std::fs::create_dir_all(&vide).unwrap();
    let (vu, s) = demarrer(&origine, Some(&vide), jeton).await;
    assert!(vu.is_err_and(|e| e.contains("introuvable")));
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    // Une panne passagère ne ferme pas un ENT vérifié depuis peu ; dans le doute (vérifié il y a longtemps), elle le ferme.
    assert_eq!(
        demarrer(&origine, Some(stockage), jeton).await,
        (Ok(false), StatusCode::OK)
    );
    let (vu, s) = demarrer(&origine, None, jeton).await;
    assert!(vu.is_err());
    assert_eq!(s, StatusCode::OK, "vérifié depuis peu");
    sqlx::query("UPDATE cons_rejeu_etat SET verifie_le = now() - interval '3 hours'")
        .execute(&pool)
        .await
        .unwrap();
    let (vu, s) = demarrer(&origine, None, jeton).await;
    assert!(vu.is_err());
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    // Il rouvre seul à la première vérification réussie.
    assert_eq!(
        demarrer(&origine, Some(stockage), jeton).await,
        (Ok(false), StatusCode::OK)
    );

    // 2. La sauvegarde.
    let sauvegarde = dossier.join("ent.dump");
    let o = Command::new("pg_dump")
        .args([
            "-w",
            "--format=custom",
            "--no-owner",
            "--no-privileges",
            "--file",
        ])
        .arg(&sauvegarde)
        .arg(&origine)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", texte(&o));

    // 3. Après elle : le dossier arrive au bout de sa durée, la photo est effacée sur demande, le compte est anonymisé,
    //    l'établissement est supprimé en fin de contrat.
    sans_garde(&pool, &[
        ("INSERT INTO cons_lot (id, etablissement_id, categorie_code, regle_version, sort_final, visa_exige, validations_requises, etat,
                                graine_echantillon, jour_de_reference)
          VALUES ($1, $2, 'scol.dossier', 1, 'destruction', false, 1, 'en_execution', 1, public.ent_aujourdhui())", &[lot, t.etab]),
        ("INSERT INTO cons_lot_objet (id, etablissement_id, lot_id, objet_type, objet_id) VALUES ($1, $2, $3, 'eleve', $4)",
            &[objet, t.etab, lot, t.eleve]),
        ("INSERT INTO cons_regle (id, etablissement_id, categorie_code, version, utilite_mois, intermediaire_mois, sort_final, visa_exige,
                                  version_catalogue, etat, valide_par_compte_id, valide_le)
          VALUES (gen_random_uuid(), $1, 'scol.dossier', 900, 12, 120, 'destruction', false, 'essai', 'validee', $2, now())", &[t.etab, dir]),
        ("INSERT INTO cons_intermediaire (id, etablissement_id, categorie_code, objet_type, objet_id, par)
          VALUES (gen_random_uuid(), $1, 'scol.dossier', 'eleve', $2, 'sys')", &[t.etab, t.eleve]),
        ("INSERT INTO cons_lot_validation (id, etablissement_id, lot_id, par_compte_id, par_personne_id)
          VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid())", &[t.etab, lot, dir]),
        ("INSERT INTO cons_effacement (id, etablissement_id, demande_id, categorie_code, objet_type, objet_id, etat, execute_le)
          VALUES ($1, $2, gen_random_uuid(), 'vie.pratique', 'eleve_photo', $3, 'execute', now())", &[effacement, t.etab, t.photo]),
        ("UPDATE ent_eleve SET photo_key = NULL WHERE id = $1", &[t.photo]),
        ("DELETE FROM ent_eleve_photo WHERE eleve_id = $1", &[t.photo]),
        ("UPDATE cons_fin_contrat SET etat = 'suppression_approuvee', export_reference = 'manifeste', export_verifie_le = now(),
                 export_verifie_par_compte_id = $2, archives_remises_le = public.ent_aujourdhui(), archives_remises_a = 'Archives' WHERE id = $1", &[fin, dir]),
    ]).await;
    let r = ent
        .conservation_executer_lot(t.etab, lot, &ExecuteurSocles::new(pool.clone()))
        .await
        .unwrap();
    assert_eq!((r.anonymises + r.detruits, r.refuses), (1, 0));
    ent.conservation_copier_registre(t.etab).await.unwrap();
    ent.comptes_inactifs_anonymiser(chrono::Utc::now())
        .await
        .unwrap();
    let nom: String = sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
        .bind(t.parti)
        .fetch_one(&pool)
        .await
        .unwrap();
    let parti = t.parti.to_string();
    let attestation = dossier.join("attestation.txt");
    let (code, sortie) = outil(
        &origine,
        stockage,
        &[
            "supprimer-etablissement",
            &parti,
            "--executer",
            "--nom",
            &nom,
            "--attestation",
            attestation.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{sortie}");
    t.verifier_effaces(&pool, "base d'origine").await;
    assert!(
        !ent.rejeu_verifier_partout().await.unwrap(),
        "la base d'origine est à jour"
    );

    // Un effacement noté au journal sans confirmation : la validation a échoué.
    sans_garde(&pool, &[("INSERT INTO ent_compte_inactivite (user_id, prevenu_le) VALUES ($1, now() - interval '40 days')", &[jamais])]).await;
    ent.comptes_inactifs_anonymiser(chrono::Utc::now())
        .await
        .unwrap();
    let (lignee, numero): (Uuid, i64) = sqlx::query_as(
        "SELECT r.lignee, j.numero FROM cons_journal_effacement j, cons_rejeu_etat r
          WHERE r.lignee IS NOT NULL AND j.objet_id = $1 AND j.confirme_le IS NOT NULL",
    )
    .bind(jamais)
    .fetch_one(&pool)
    .await
    .unwrap();
    let confirmation = stockage
        .join(lignee.to_string())
        .join("journal_effacements_valides")
        .join(format!("{}.json", Uuid::from_u128(numero as u128)));
    std::fs::remove_file(&confirmation).unwrap();

    // Le journal gardé hors de la base ne porte aucun nom ni aucune adresse.
    let mut dossiers = vec![stockage.to_path_buf()];
    let mut journal = 0;
    while let Some(d) = dossiers.pop() {
        for f in std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()) {
            if f.is_dir() {
                dossiers.push(f);
            } else if f.to_string_lossy().contains("journal_effacements")
                || f.to_string_lossy().contains("conservation_registre")
            {
                let c = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).to_lowercase();
                assert!(
                    !c.contains("zola") && !c.contains('@') && !c.contains("archives"),
                    "{c}"
                );
                journal += 1;
            }
        }
    }
    assert!(journal >= 3, "{journal} fichier(s) au journal");

    // 4. La restauration ramène tout : l'ENT est fermé à tous, direction comprise.
    let restauree = avec_base(url, &noms[1]);
    let pool_b = restaurer(admin, url, &sauvegarde, &noms[1]).await;
    let (nom_b, photo_b, adresse_b, membres_b) = t.lire(&pool_b).await;
    assert!(
        nom_b == "Zola" && photo_b && adresse_b.starts_with("zola-") && membres_b > 0,
        "la sauvegarde ramène tout"
    );
    let etat = AppState::nouveau(PgEnt::connect(&restauree).await.unwrap());
    let b = app(etat.clone());
    assert_eq!(statut(&b, jeton).await, StatusCode::SERVICE_UNAVAILABLE);

    // Même restaurée sans le script (instantané de l'hébergeur), la base se découvre en retard sur le journal.
    sqlx::query("UPDATE cons_rejeu_etat SET attendu = false")
        .execute(&pool_b)
        .await
        .unwrap();
    assert!(etat.ent.rejeu_verifier_partout().await.unwrap());
    assert!(etat.ent.rejeu_verifier(t.etab).await.unwrap());

    // Un essai à blanc ne refait rien ; un mauvais stockage est une erreur, pas une absence d'effacement.
    let (code, sortie) = outil(&restauree, stockage, &["rejouer-suppressions"]);
    assert_eq!(code, 2, "{sortie}");
    assert!(
        sortie.contains("Établissements supprimés : 1 ; comptes anonymisés : 1"),
        "{sortie}"
    );
    assert!(
        sortie.contains("1 lot(s), 1 dossier(s), 1 effacement(s)"),
        "{sortie}"
    );
    assert_eq!(t.lire(&pool_b).await.0, "Zola");
    assert!(
        etat.ent.rejeu_attendu(None).await.unwrap(),
        "toujours fermé"
    );
    let (code, sortie) = outil(
        &restauree,
        stockage,
        &["rejouer-suppressions", "--journal-perdu"],
    );
    assert_eq!(code, 1, "la base restaurée ne fait pas foi : {sortie}");

    // 5. Le rejeu : plus rien ne subsiste, et l'ENT rouvre sans redémarrage.
    let (code, sortie) = outil(
        &restauree,
        stockage,
        &["rejouer-suppressions", "--executer"],
    );
    assert_eq!(code, 0, "{sortie}");
    t.verifier_effaces(&pool_b, "après le rejeu").await;
    let photos: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_eleve_photo WHERE eleve_id = $1")
            .bind(t.photo)
            .fetch_one(&pool_b)
            .await
            .unwrap();
    assert_eq!(
        photos, 0,
        "la ligne photo revenue avec la sauvegarde est refaite effacée"
    );
    let fin_b: String = sqlx::query_scalar("SELECT etat FROM cons_fin_contrat WHERE id = $1")
        .bind(fin)
        .fetch_one(&pool_b)
        .await
        .unwrap();
    assert_eq!(fin_b, "supprimee");
    // Jamais validé : pas rejoué, et l'ENT ne reste pas fermé pour lui.
    assert!(adresse(&pool_b, jamais).await.starts_with("zola-"));
    let n = sqlx::query(
        "DELETE FROM cons_journal_effacement WHERE nature = 'annule' AND objet_id = $1",
    )
    .bind(jamais)
    .execute(&pool_b)
    .await
    .unwrap()
    .rows_affected();
    assert_eq!(n, 1);
    assert!(!etat.ent.rejeu_verifier_partout().await.unwrap());
    // L'état d'ouverture est gardé dix secondes.
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    assert_eq!(statut(&b, jeton).await, StatusCode::OK);
    let autre = dossier.join("autre-stockage");
    std::fs::create_dir_all(&autre).unwrap();
    // Le numéro est de nouveau pris ; une vraie anonymisation, plus tard, prend le suivant.
    sans_garde(&pool_b, &[("INSERT INTO ent_compte_inactivite (user_id, prevenu_le) VALUES ($1, now() - interval '40 days')
          ON CONFLICT (user_id) DO UPDATE SET prevenu_le = EXCLUDED.prevenu_le, anonymise_le = NULL", &[jamais])]).await;
    etat.ent
        .comptes_inactifs_anonymiser(chrono::Utc::now())
        .await
        .unwrap();
    let natures: Vec<String> =
        sqlx::query_scalar("SELECT nature FROM cons_journal_effacement ORDER BY numero")
            .fetch_all(&pool_b)
            .await
            .unwrap();
    assert_eq!(natures, ["compte", "etablissement", "annule", "compte"]);
    let (code, sortie) = outil(&restauree, &autre, &["rejouer-suppressions", "--executer"]);
    assert_eq!(code, 1, "journal introuvable : {sortie}");

    // 6. La vie reprend sur la base restaurée ; une seconde restauration de la même sauvegarde ne ramène toujours rien, effacement
    //    accordé compris alors que sa demande a disparu.
    etat.ent.conservation_copier_registre(t.etab).await.unwrap();
    let pool_c = restaurer(admin, url, &sauvegarde, &noms[2]).await;
    assert_eq!(t.lire(&pool_c).await.0, "Zola");
    // Cette fois comme sur une base gérée par un hébergeur : un rôle propriétaire, mais sans aucun droit de superutilisateur.
    let gere = role_ordinaire(admin, &pool_c, url, &noms[2]).await;
    let (code, sortie) = outil(&gere, stockage, &["rejouer-suppressions", "--executer"]);
    assert_eq!(code, 0, "{sortie}");
    t.verifier_effaces(&pool_c, "après la seconde restauration")
        .await;
    assert!(
        adresse(&pool_c, jamais).await.ends_with("@anonyme.invalid"),
        "validé cette fois : rejoué"
    );
    let gardes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_trigger WHERE NOT tgisinternal AND tgenabled = 'D'",
    )
    .fetch_one(&pool_c)
    .await
    .unwrap();
    assert_eq!(gardes, 0, "toutes les gardes sont remises");
}
