#![cfg(feature = "labo")]
//! Socle 30 — le copilote agrège par classe, niveau, cycle et établissement : scénarios sur base (labo) qui rejouent
//! les questions de `demo/SCENARIOS_DEMO.md` §2 (« élèves de 3e avec plus de N absences », « situation financière »,
//! effectif, retards, moyennes, élèves en difficulté, impayés par niveau).
//!
//! Chaque scénario part d'un établissement neuf (`seed_labo_cast`) : les comptes sont exacts. Test d'intégration contre la
//! base locale ; sans `ENT_DATABASE_URL`, il s'ignore en local et échoue en CI (`CI` défini).

use chrono::{Duration, NaiveDate};
use domain_eleve::evaluation_moteur::StatutCalcul;
use domain_eleve::{annee_scolaire_de, CreateEleve, CreerFacture, LigneFactureCmd};
use ent_auth::{Action, Portee, Role};
use ent_db::evaluations_v1::{EcrireResultat, SourceResultat};
use ent_db::{Droit, LaboCast, PgEnt, ReponseCopilote, RoleSaisie};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// Base de labo : le propriétaire (`PgEnt`) et un pool direct pour poser les données de mise en scène.
struct Labo {
    ent: PgEnt,
    pool: PgPool,
}

impl Labo {
    fn pool_verif(&self) -> &PgPool {
        &self.pool
    }
}

async fn labo() -> Option<(Labo, LaboCast)> {
    let url = ent_db::url_base_de_test()?;
    let ent = PgEnt::connect(&url).await.expect("connexion");
    ent.migrate().await.expect("migrations");
    let pool = PgPool::connect(&url).await.expect("pool");
    let cast = ent.seed_labo_cast().await.expect("jeu de labo");
    Some((Labo { ent, pool }, cast))
}

async fn affecter(l: &Labo, etab: Uuid, annee: Uuid, eleve: Uuid, classe: Uuid, debut: NaiveDate) {
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut, source)
         VALUES ($1, $2, $3, $4, $5, $6, 'saisie')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(classe)
    .bind(debut)
    .execute(l.pool_verif())
    .await
    .unwrap();
}

async fn nouveau_foyer(l: &Labo, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1,$2,'Foyer de test')",
    )
    .bind(id)
    .bind(etab)
    .execute(l.pool_verif())
    .await
    .unwrap();
    id
}

async fn nouvel_utilisateur(l: &Labo, etab: Uuid, base: &str, nom: &str) -> Uuid {
    let user = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at)
         VALUES ($1,$2,'x',$3, now(), now())",
    )
    .bind(user)
    .bind(format!("{}-{}@ent.lab", nom.to_lowercase(), user.simple()))
    .bind(nom)
    .execute(l.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1,$2,$3, now())")
        .bind(user)
        .bind(etab)
        .bind(base)
        .execute(l.pool_verif())
        .await
        .unwrap();
    user
}

enum Bind {
    U(Uuid),
    T(String),
}

fn u(x: Uuid) -> Bind {
    Bind::U(x)
}

fn t(x: &str) -> Bind {
    Bind::T(x.to_string())
}

async fn exec(l: &Labo, sql: &str, binds: Vec<Bind>) {
    let mut q = sqlx::query(sql);
    for b in binds {
        q = match b {
            Bind::U(x) => q.bind(x),
            Bind::T(x) => q.bind(x),
        };
    }
    q.execute(l.pool_verif())
        .await
        .unwrap_or_else(|e| panic!("{sql} : {e}"));
}

fn note(ev: Uuid, eleve: Uuid, valeur_m: i64) -> EcrireResultat {
    EcrireResultat {
        evaluation_id: ev,
        eleve_id: eleve,
        statut: StatutCalcul::Note,
        valeur_m: Some(valeur_m),
        motif: None,
        commentaire_eleve: None,
        source: SourceResultat::Saisie,
    }
}

struct Monde {
    etab: Uuid,
    jour: NaiveDate,
    annee: Uuid,
    annee_debut: NaiveDate,
    tom: Uuid,
    alix: Uuid,
    noe: Uuid,
    zoe: Uuid,
    classe_3a: Uuid,
    classe_3b: Uuid,
    foyer_tom: Uuid,
}

async fn eleve(l: &Labo, etab: Uuid, prenom: &str, nom: &str, classe: &str) -> Uuid {
    l.ent
        .create_eleve(CreateEleve {
            etablissement_id: etab,
            nom: nom.into(),
            prenom: prenom.into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            classe: Some(classe.into()),
            regime: None,
            mef: None,
            site: None,
            date_entree: None,
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id
}

async fn classe(l: &Labo, etab: Uuid, annee: Uuid, code: &str, niveau: &str) -> Uuid {
    let id = Uuid::new_v4();
    exec(
        l,
        "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau) VALUES ($1, $2, $3, $4, $4, $5)",
        vec![u(id), u(etab), u(annee), t(code), t(niveau)],
    )
    .await;
    id
}

/// Quatre élèves de 3e (Tom, Alix, Noé en 3A ; Zoé en 3B) à côté du labo (4B, 5A, 6A) : absences, retards, factures.
async fn monde(l: &Labo, cast: &LaboCast) -> Monde {
    let etab = cast.etablissement_id;
    let jour = l.ent.aujourdhui_etablissement(etab).await.unwrap();
    let (annee, annee_debut, _annee_fin): (Uuid, NaiveDate, NaiveDate) = sqlx::query_as(
        "SELECT id, date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2",
    )
    .bind(etab)
    .bind(jour)
    .fetch_one(l.pool_verif())
    .await
    .unwrap();
    // Le labo a déjà une 3C (Cedric, Neville) : on l'archive, le niveau 3e ne contient plus que le monde de ce test.
    sqlx::query(
        "UPDATE ent_classe SET archivee_le = now() WHERE etablissement_id = $1 AND code = '3C'",
    )
    .bind(etab)
    .execute(l.pool_verif())
    .await
    .unwrap();
    let classe_3a = classe(l, etab, annee, "3A", "3e").await;
    let classe_3b = classe(l, etab, annee, "3B", "3e").await;
    let debut = annee_debut;
    let tom = eleve(l, etab, "Tom", "Garnier", "3A").await;
    let alix = eleve(l, etab, "Alix", "Perrin", "3A").await;
    let noe = eleve(l, etab, "Noé", "Bellamy", "3A").await;
    let zoe = eleve(l, etab, "Zoé", "Colin", "3B").await;
    for (e, c) in [
        (tom, classe_3a),
        (alix, classe_3a),
        (noe, classe_3a),
        (zoe, classe_3b),
    ] {
        affecter(l, etab, annee, e, c, debut).await;
    }

    // Absences à traiter : Tom 4, Alix 2, Zoé 1 (jours distincts, dans les 30 derniers jours).
    let motif: String =
        sqlx::query_scalar("SELECT code FROM ent_absence_motif ORDER BY code LIMIT 1")
            .fetch_one(l.pool_verif())
            .await
            .unwrap();
    for (e, n) in [(tom, 4), (alix, 2), (zoe, 1)] {
        for i in 1..=n {
            let jour_abs = jour - Duration::days(i);
            sqlx::query(
                "INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut, created_at)
                 VALUES ($1, $2, $3, $4, $4, $5, 'a_traiter', now())",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(e)
            .bind(jour_abs)
            .bind(&motif)
            .execute(l.pool_verif())
            .await
            .unwrap();
        }
    }
    // Retards : Tom 3, Zoé 1.
    for (e, n) in [(tom, 3), (zoe, 1)] {
        for i in 1..=n {
            sqlx::query("INSERT INTO ent_retard (id, etablissement_id, eleve_id, jour) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(e)
                .bind(jour - Duration::days(i))
                .execute(l.pool_verif())
                .await
                .unwrap();
        }
    }
    let foyer_tom = nouveau_foyer(l, etab).await;
    Monde {
        etab,
        jour,
        annee,
        annee_debut,
        tom,
        alix,
        noe,
        zoe,
        classe_3a,
        classe_3b,
        foyer_tom,
    }
}

async fn demander(l: &Labo, m: &Monde, user: Uuid, role: Role, question: &str) -> ReponseCopilote {
    l.ent
        .copilote_repondre(m.etab, user, role.as_str(), question)
        .await
        .unwrap_or_else(|e| panic!("{question} : {e:?}"))
}

fn noms(rep: &ReponseCopilote) -> Vec<String> {
    rep.donnees["eleves"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|e| {
                    format!(
                        "{} {}",
                        e["prenom"].as_str().unwrap_or(""),
                        e["nom"].as_str().unwrap_or("")
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// §2 : « Quels élèves de 3e ont plus de N absences non justifiées ? » — par niveau, seuil strict, classe affichée, lien
/// vers le dossier ; aucun élève d'un autre niveau.
#[tokio::test]
async fn copilote_agrege_les_absences_par_niveau() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let cpe = cast.cpe.user_id;

    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Quels élèves de 3e ont plus de 3 absences non justifiées ?",
    )
    .await;
    assert_eq!(rep.intention, "absences_non_justifiees");
    assert!(!rep.refusee, "{}", rep.reponse);
    assert_eq!(noms(&rep), ["Tom Garnier"], "{}", rep.reponse);
    assert_eq!(rep.donnees["eleves"][0]["classe"], "3A");
    assert_eq!(rep.donnees["eleves"][0]["total"], 4);
    assert!(rep.donnees["eleves"][0]["lien"]
        .as_str()
        .unwrap()
        .ends_with(&m.tom.to_string()));
    assert!(
        rep.reponse.contains("Tom Garnier (3A) : 4"),
        "{}",
        rep.reponse
    );
    assert_eq!(rep.donnees["perimetre"], "niveau 3e");

    // Sans seuil : les trois élèves de 3e, rien d'autre (Harry, en 4B, a une absence seedée).
    let rep = demander(&l, &m, cpe, Role::Cpe, "absences non justifiées des 3e").await;
    assert_eq!(noms(&rep), ["Tom Garnier", "Alix Perrin", "Zoé Colin"]);
    assert_eq!(rep.donnees["total"], 7);
    // Répartition par classe (3A : Tom + Alix, 3B : Zoé).
    let groupes: Vec<(String, i64)> = rep.donnees["groupes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["libelle"].as_str().unwrap().to_string(),
                g["total"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(groupes, [("3A".to_string(), 6), ("3B".to_string(), 1)]);

    // « troisième » et « 3ème » donnent la même réponse que « 3e ».
    for q in [
        "absences non justifiées en troisième",
        "absences non justifiées des 3ème",
    ] {
        assert_eq!(
            demander(&l, &m, cpe, Role::Cpe, q).await.donnees["total"],
            7,
            "{q}"
        );
    }
    // Une classe précise reste une classe.
    let rep = demander(&l, &m, cpe, Role::Cpe, "absences non justifiées de la 3B").await;
    assert_eq!(rep.donnees["total"], 1);
    assert_eq!(rep.donnees["classe"], "3B");
    // Le collège entier : plus que les seules 3e, réparti par niveau (la 3e y figure).
    let rep = demander(&l, &m, cpe, Role::Cpe, "absences non justifiées au collège").await;
    assert!(rep.donnees["total"].as_i64().unwrap() >= 7);
    assert_eq!(rep.donnees["regroupement"], "niveau");
    assert!(rep.donnees["groupes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["libelle"] == "3e" && g["total"] == 7));
    // Niveau sans classe : réponse honnête, sans rien révéler.
    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "absences non justifiées en terminale",
    )
    .await;
    assert_eq!(rep.intention, "classe_introuvable");
    // Seuil jamais atteint : aucune liste, pas de nom.
    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Quels élèves de 3e ont plus de 10 absences non justifiées ?",
    )
    .await;
    assert!(noms(&rep).is_empty());
    assert_eq!(rep.donnees["total"], 0);
    // La comptabilité ne lit pas l'assiduité.
    let compta = demander(
        &l,
        &m,
        cast.compta.user_id,
        Role::Compta,
        "absences non justifiées des 3e",
    )
    .await;
    assert!(compta.refusee, "la comptabilité ne lit pas les absences");
}

/// Effectif par classe, niveau, cycle, établissement et « par niveau ».
#[tokio::test]
async fn copilote_agrege_l_effectif_par_niveau_cycle_et_etablissement() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let adm = cast.administratif.user_id;

    let rep = demander(&l, &m, adm, Role::Administratif, "Combien d'élèves en 3e ?").await;
    assert_eq!(rep.intention, "effectif");
    assert_eq!(rep.donnees["effectif"], 4, "{}", rep.reponse);
    assert!(
        rep.reponse.contains("3A 3") && rep.reponse.contains("3B 1"),
        "{}",
        rep.reponse
    );
    let rep = demander(&l, &m, adm, Role::Administratif, "Combien d'élèves en 3A ?").await;
    assert_eq!(rep.donnees["effectif"], 3);
    assert_eq!(rep.donnees["classe"], "3A");

    // Le labo : 4B compte 3 élèves, c'est la seule classe de 4e.
    let q4b = demander(&l, &m, adm, Role::Administratif, "effectif de la 4B")
        .await
        .donnees["effectif"]
        .as_i64()
        .unwrap();
    let q4e = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves en 4ème ?",
    )
    .await;
    assert_eq!(q4e.donnees["effectif"].as_i64(), Some(q4b));

    // Par niveau : une ligne par niveau, dans l'ordre 6e, 5e, 4e, 3e ; la somme fait l'effectif de l'ensemble.
    let rep = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves par niveau ?",
    )
    .await;
    let libelles: Vec<&str> = rep.donnees["groupes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["libelle"].as_str().unwrap())
        .collect();
    assert_eq!(libelles, ["6e", "5e", "4e", "3e"], "{}", rep.reponse);
    let somme: i64 = rep.donnees["groupes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["eleves"].as_i64().unwrap())
        .sum();
    assert_eq!(rep.donnees["effectif"].as_i64(), Some(somme));
    // Le collège contient les mêmes élèves ; un cycle plus étroit en contient moins.
    let college = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves au collège ?",
    )
    .await;
    assert_eq!(college.donnees["effectif"].as_i64(), Some(somme));
    let cycle4 = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves en cycle 4 ?",
    )
    .await;
    assert!(cycle4.donnees["effectif"].as_i64().unwrap() < somme);
    assert!(cycle4.donnees["effectif"].as_i64().unwrap() >= 4 + q4b);
    // Les élèves sans classe sont annoncés : la somme par niveau n'est pas l'effectif.
    let total_reel = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves au total ?",
    )
    .await
    .donnees["effectif"]
        .as_i64()
        .unwrap();
    assert_eq!(
        rep.donnees["sans_classe"].as_i64(),
        Some(total_reel - somme),
        "{}",
        rep.reponse
    );
    assert_eq!(
        rep.reponse.contains("sans classe"),
        total_reel > somme,
        "{}",
        rep.reponse
    );
    // Total établissement : jamais moins que les classes.
    let total = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves au total ?",
    )
    .await;
    assert!(total.donnees["effectif"].as_i64().unwrap() >= somme);
    // Lycée : aucune classe de lycée dans ce labo.
    let lycee = demander(
        &l,
        &m,
        adm,
        Role::Administratif,
        "Combien d'élèves au lycée ?",
    )
    .await;
    assert_eq!(lycee.intention, "classe_introuvable");
}

/// Portée : un personnel qui ne lit que la classe 3A voit les chiffres de la 3A, pas ceux de la 3B ni des autres niveaux.
/// La vie scolaire voit l'annuaire de tous les élèves : elle obtient un effectif, qui n'est qu'un nombre.
#[tokio::test]
async fn copilote_donne_l_effectif_a_la_vie_scolaire() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let cpe = nouvel_utilisateur(&l, m.etab, Role::Cpe.as_str(), "CpeEffectif").await;
    let rep = demander(&l, &m, cpe, Role::Cpe, "Combien d'élèves en 3e ?").await;
    assert!(!rep.refusee, "{}", rep.reponse);
    assert_eq!(rep.donnees["effectif"], 4, "{}", rep.reponse);
}

/// Les appels manquants suivent le droit de l'écran de vie scolaire (`appel.verifier`), et ne nomment aucun élève.
#[tokio::test]
async fn copilote_dit_les_appels_manquants_au_seul_droit_qui_les_voit() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let cpe = nouvel_utilisateur(&l, m.etab, Role::Cpe.as_str(), "CpeAppels").await;
    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Quels appels manquent aujourd'hui ?",
    )
    .await;
    assert!(!rep.refusee, "{}", rep.reponse);
    assert_eq!(rep.intention, "appels_manquants");
    assert!(rep.donnees["total"].is_u64(), "{}", rep.donnees);
    let refus = demander(
        &l,
        &m,
        cast.compta.user_id,
        Role::Compta,
        "Quels appels manquent aujourd'hui ?",
    )
    .await;
    assert!(refus.refusee, "{}", refus.reponse);
}

#[tokio::test]
async fn copilote_repond_aux_questions_du_quotidien_avec_les_droits_des_ecrans() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let cpe = nouvel_utilisateur(&l, m.etab, Role::Cpe.as_str(), "CpeQuotidien").await;
    for (question, intention) in [
        ("Emploi du temps de la 3A demain ?", "emploi_du_temps"),
        ("Mes cours aujourd'hui ?", "emploi_du_temps"),
        ("Quelles salles sont libres à 14h ?", "salles_libres"),
        (
            "Qu'est-ce qu'on mange à la cantine demain ?",
            "menu_cantine",
        ),
        ("Quel est le programme de la semaine ?", "programme_semaine"),
    ] {
        let rep = demander(&l, &m, cpe, Role::Cpe, question).await;
        assert_eq!(rep.intention, intention, "{question}");
        assert!(!rep.refusee, "{question} : {}", rep.reponse);
        // Un compte de famille n'obtient rien par le copilote.
        let parent = nouvel_utilisateur(&l, m.etab, Role::Parent.as_str(), "ParentQuotidien").await;
        let refus = demander(&l, &m, parent, Role::Parent, question).await;
        assert!(refus.refusee, "{question} : {}", refus.reponse);
    }
}

#[tokio::test]
async fn copilote_agrege_dans_la_portee_de_la_personne() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let prof = nouvel_utilisateur(&l, m.etab, Role::Prof.as_str(), "ProfTroisiemeA").await;
    let droits = [Action::ElevesLire, Action::AbsencesLire, Action::NotesLire]
        .into_iter()
        .map(|a| Droit {
            action: a,
            portee: Portee::Designes,
            cibles: vec![m.classe_3a],
        })
        .collect();
    let role = l
        .ent
        .creer_role_for_actor(
            m.etab,
            cast.admin.user_id,
            "admin",
            RoleSaisie {
                nom: format!("Troisième A {}", Uuid::new_v4().simple()),
                description: None,
                modele: None,
                droits,
            },
        )
        .await
        .unwrap();
    l.ent
        .attribuer_role_for_actor(m.etab, cast.admin.user_id, "admin", role.id, prof, None)
        .await
        .unwrap();

    // Effectif de la 3e : 3 (la 3A), pas 4 ; la 3B n'est pas devinable.
    let rep = demander(&l, &m, prof, Role::Prof, "Combien d'élèves en 3e ?").await;
    assert_eq!(rep.donnees["effectif"], 3, "{}", rep.reponse);
    assert!(
        rep.reponse.contains("dans votre périmètre"),
        "{}",
        rep.reponse
    );
    let hors = demander(&l, &m, prof, Role::Prof, "Combien d'élèves en 3B ?").await;
    let inconnue = demander(&l, &m, prof, Role::Prof, "Combien d'élèves en 3Z ?").await;
    assert_eq!(hors.intention, "classe_introuvable");
    assert_eq!(hors.donnees, inconnue.donnees);
    // L'avis se donne sur sa propre demande seulement (socle 30, CH10).
    let jid = hors.journal_id.expect("demande journalisée");
    l.ent
        .ia_retour_poser(
            m.etab,
            prof,
            Role::Prof.as_str(),
            jid,
            false,
            Some("incomplet"),
        )
        .await
        .unwrap();
    assert!(l
        .ent
        .ia_retour_poser(m.etab, cast.admin.user_id, "admin", jid, true, None)
        .await
        .is_err());
    // Tableau des coûts : des compteurs par fonction, réservés à la direction.
    l.ent
        .ia_envoi_reserver(m.etab, prof, ent_ia::Profil::Personnel, "texte.reformuler")
        .await
        .unwrap()
        .expect("quota libre");
    let couts = l
        .ent
        .ia_couts_du_mois(m.etab, cast.admin.user_id, "admin")
        .await
        .unwrap();
    assert!(
        couts
            .iter()
            .any(|c| c.tache_code == "texte.reformuler" && c.demandes == 1),
        "{couts:?}"
    );
    assert!(l
        .ent
        .ia_couts_du_mois(m.etab, prof, Role::Prof.as_str())
        .await
        .is_err());
    assert_eq!(
        demander(&l, &m, prof, Role::Prof, "Combien d'élèves en 4e ?")
            .await
            .intention,
        "classe_introuvable"
    );
    // Absences : Zoé (3B) n'apparaît pas ; les chiffres ne couvrent que la 3A.
    let rep = demander(&l, &m, prof, Role::Prof, "absences non justifiées des 3e").await;
    assert_eq!(noms(&rep), ["Tom Garnier", "Alix Perrin"]);
    assert_eq!(rep.donnees["total"], 6);
    // Établissement entier : ses seuls élèves.
    let rep = demander(
        &l,
        &m,
        prof,
        Role::Prof,
        "absences non justifiées depuis 30 jours",
    )
    .await;
    assert!(
        noms(&rep)
            .iter()
            .all(|n| n == "Tom Garnier" || n == "Alix Perrin"),
        "{:?}",
        noms(&rep)
    );
}

/// Retards par niveau : seuil strict, tri, même cloisonnement.
#[tokio::test]
async fn copilote_agrege_les_retards() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let cpe = cast.cpe.user_id;

    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Quels élèves de 3e ont le plus de retards ?",
    )
    .await;
    assert_eq!(rep.intention, "retards");
    assert_eq!(noms(&rep), ["Tom Garnier", "Zoé Colin"], "{}", rep.reponse);
    assert_eq!(rep.donnees["total"], 4);
    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Qui a plus de 2 retards depuis 15 jours en 3e ?",
    )
    .await;
    assert_eq!(noms(&rep), ["Tom Garnier"]);
    // Fenêtre : « depuis 1 jour » ne garde que le retard de la veille.
    let rep = demander(&l, &m, cpe, Role::Cpe, "retards des 3e depuis 1 jour").await;
    assert_eq!(rep.donnees["total"], 2);
    // La comptabilité ne lit pas l'assiduité.
    assert!(
        demander(&l, &m, cast.compta.user_id, Role::Compta, "retards des 3e")
            .await
            .refusee
    );

    // Le registre d'assiduité ne se lit qu'avec la vérification des appels : un professeur ne l'obtient pas par l'assistant.
    sqlx::query(
        "INSERT INTO ent_asd_retard (id, etablissement_id, eleve_id, jour, arrivee_heure, minutes, motif_code, cree_par)
         SELECT $1, etablissement_id, id, $3, '08:10', 10, 'transport', $4 FROM ent_eleve
          WHERE etablissement_id = $2 AND classe = '4B' AND prenom = 'Harry'",
    )
    .bind(Uuid::new_v4())
    .bind(m.etab)
    .bind(m.jour - Duration::days(1))
    .bind(cpe)
    .execute(l.pool_verif())
    .await
    .unwrap();
    let rep = demander(&l, &m, cpe, Role::Cpe, "retards de la 4B").await;
    assert_eq!(rep.donnees["total"], 1, "{}", rep.reponse);
    let rep = demander(&l, &m, cast.prof.user_id, Role::Prof, "retards de la 4B").await;
    assert_eq!(rep.donnees["total"], 0, "{}", rep.reponse);
    assert!(rep.reponse.contains("notés à l'appel"), "{}", rep.reponse);
}

/// Questions nominatives du quotidien : absents du jour, liste d'une classe, équipe, « mes classes », chacune dans les droits.
#[tokio::test]
async fn copilote_repond_aux_questions_nominatives_dans_les_droits() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let (cpe, prof) = (cast.cpe.user_id, cast.prof.user_id);

    let rep = demander(&l, &m, cpe, Role::Cpe, "Liste des élèves de la 3A").await;
    assert_eq!(rep.intention, "liste_eleves", "{}", rep.reponse);
    assert_eq!(
        noms(&rep),
        ["Noé Bellamy", "Tom Garnier", "Alix Perrin"],
        "{}",
        rep.reponse
    );
    // Le professeur de la 4B ne liste pas la 3A, et ses classes ne sont que les siennes.
    let rep = demander(&l, &m, prof, Role::Prof, "Liste des élèves de la 3A").await;
    assert!(noms(&rep).is_empty(), "{}", rep.reponse);
    let rep = demander(&l, &m, prof, Role::Prof, "Liste des élèves de mes classes").await;
    assert_eq!(noms(&rep).len(), 3, "{}", rep.reponse);
    assert!(
        rep.donnees["eleves"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["classe"] == "4B"),
        "{}",
        rep.reponse
    );
    let rep = demander(
        &l,
        &m,
        prof,
        Role::Prof,
        "Combien d'élèves dans ma classe ?",
    )
    .await;
    assert_eq!(rep.donnees["effectif"], 3, "{}", rep.reponse);
    // Qui voit tout l'établissement doit nommer la classe.
    let rep = demander(
        &l,
        &m,
        cpe,
        Role::Cpe,
        "Combien d'élèves dans mes classes ?",
    )
    .await;
    assert_eq!(rep.intention, "precision", "{}", rep.reponse);
    let rep = demander(&l, &m, cpe, Role::Cpe, "Liste des élèves de 3e").await;
    assert_eq!(rep.intention, "precision", "{}", rep.reponse);

    sqlx::query(
        "INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif)
         SELECT $1, $2, $3, $4, $4, motif FROM ent_absence WHERE etablissement_id = $2 LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(m.etab)
    .bind(m.tom)
    .bind(m.jour)
    .execute(l.pool_verif())
    .await
    .unwrap();
    let rep = demander(&l, &m, cpe, Role::Cpe, "Qui est absent aujourd'hui ?").await;
    assert_eq!(rep.intention, "absents_du_jour", "{}", rep.reponse);
    assert!(
        noms(&rep).contains(&"Tom Garnier".to_string()),
        "{}",
        rep.reponse
    );
    let rep = demander(&l, &m, prof, Role::Prof, "Qui est absent aujourd'hui ?").await;
    assert!(
        !noms(&rep).contains(&"Tom Garnier".to_string()),
        "{}",
        rep.reponse
    );
    assert!(
        demander(
            &l,
            &m,
            cast.compta.user_id,
            Role::Compta,
            "Qui est absent aujourd'hui ?"
        )
        .await
        .refusee
    );
    // Finalement présent : l'absence annulée ne le fait plus figurer parmi les absents.
    sqlx::query("UPDATE ent_absence SET statut = 'annulee_present' WHERE etablissement_id = $1 AND eleve_id = $2 AND debut = $3")
        .bind(m.etab)
        .bind(m.tom)
        .bind(m.jour)
        .execute(l.pool_verif())
        .await
        .unwrap();
    let rep = demander(&l, &m, cpe, Role::Cpe, "Qui est absent aujourd'hui ?").await;
    assert_eq!(rep.intention, "absents_du_jour", "{}", rep.reponse);
    assert!(
        !noms(&rep).contains(&"Tom Garnier".to_string()),
        "{}",
        rep.reponse
    );

    let rep = demander(
        &l,
        &m,
        cast.direction.user_id,
        Role::Direction,
        "Qui sont les professeurs de la 4B ?",
    )
    .await;
    assert_eq!(rep.intention, "equipe_classe", "{}", rep.reponse);
    for q in [
        "Liste des élèves de la 3A",
        "Qui est absent aujourd'hui ?",
        "Qui sont les professeurs de la 3A ?",
    ] {
        assert!(
            demander(&l, &m, cast.parent_lea.user_id, Role::Parent, q)
                .await
                .refusee,
            "{q}"
        );
    }
}

/// §2 : situation financière, avec le périmètre « familles de 3e » : un compteur et un montant, aucun nom.
#[tokio::test]
async fn copilote_agrege_les_impayes_par_niveau() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let compta = cast.compta.user_id;
    let jour = m.jour;
    let avant_total = demander(
        &l,
        &m,
        compta,
        Role::Compta,
        "Résume la situation financière des familles en retard.",
    )
    .await;
    assert_eq!(avant_total.intention, "impayes", "{}", avant_total.reponse);
    let (nb0, reste0) = (
        avant_total.donnees["factures_non_soldees"]
            .as_i64()
            .unwrap(),
        avant_total.donnees["reste_du_centimes"].as_i64().unwrap(),
    );

    let (facture, _) = l
        .ent
        .creer_facture_for_actor(
            Role::Compta.as_str(),
            CreerFacture {
                etablissement_id: m.etab,
                foyer_id: m.foyer_tom,
                numero: format!("F-{}", Uuid::new_v4().simple()),
                libelle: "Scolarité 3e".into(),
                nature: None,
                annee_scolaire: Some(annee_scolaire_de(jour)),
                lignes: vec![LigneFactureCmd {
                    eleve_id: Some(m.tom),
                    libelle: "Scolarité".into(),
                    quantite: 1,
                    montant_unitaire_centimes: 12_000,
                }],
                actor_user_id: compta,
            },
        )
        .await
        .unwrap();
    l.ent
        .emettre_facture_for_actor(m.etab, facture.id, compta, Role::Compta.as_str())
        .await
        .unwrap();

    // Établissement : une facture de plus, 120 € de plus.
    let rep = demander(
        &l,
        &m,
        compta,
        Role::Compta,
        "Quelles factures sont impayées ?",
    )
    .await;
    assert_eq!(rep.donnees["factures_non_soldees"].as_i64(), Some(nb0 + 1));
    assert_eq!(
        rep.donnees["reste_du_centimes"].as_i64(),
        Some(reste0 + 12_000)
    );
    // Niveau 3e : seulement la facture de Tom (les 3e n'avaient aucune facture avant).
    let rep = demander(&l, &m, compta, Role::Compta, "Impayés des familles de 3e").await;
    assert_eq!(rep.donnees["factures_non_soldees"], 1, "{}", rep.reponse);
    assert_eq!(rep.donnees["reste_du_centimes"], 12_000);
    assert_eq!(rep.donnees["foyers"], 1);
    assert!(
        rep.reponse.contains("120,00 €") && rep.reponse.contains("niveau 3e"),
        "{}",
        rep.reponse
    );
    // Aucun nom (DI-06).
    let texte = serde_json::to_string(&rep.donnees).unwrap() + &rep.reponse;
    assert!(
        !texte.contains("Garnier") && !texte.contains("Tom"),
        "{texte}"
    );
    assert!(rep.donnees.get("eleves").is_none() && rep.donnees.get("familles").is_none());
    // Un autre niveau (la 3B de Zoé n'a rien à payer) : zéro.
    let rep = demander(
        &l,
        &m,
        compta,
        Role::Compta,
        "Impayés des familles de la 3B",
    )
    .await;
    assert_eq!(rep.donnees["factures_non_soldees"], 0);
    // Les professeurs ne lisent pas les impayés, quel que soit le périmètre.
    assert!(
        demander(
            &l,
            &m,
            cast.prof.user_id,
            Role::Prof,
            "Impayés des familles de 3e"
        )
        .await
        .refusee
    );
}

/// Moyennes et élèves en difficulté : le moteur du socle 21 calcule, le copilote agrège.
#[tokio::test]
async fn copilote_agrege_les_moyennes_et_les_eleves_en_difficulte() {
    let Some((l, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&l, &cast).await;
    let dir = cast.direction.user_id;
    let prof = cast.prof.user_id;

    // Avant toute note : réponse honnête, pas de moyenne inventée.
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Quelle est la moyenne des 3e ?",
    )
    .await;
    assert_eq!(rep.intention, "moyennes");
    assert_eq!(rep.donnees["eleves_avec_moyenne"], 0, "{}", rep.reponse);

    // Le labo pose déjà le trimestre en cours (T1, de la rentrée à fin décembre) : un cours de maths par classe, une
    // évaluation publiée, quatre notes.
    let matiere = Uuid::new_v4();
    exec(
        &l,
        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Mathématiques')",
        vec![u(matiere), u(m.etab), t(&format!("MC{}", &Uuid::new_v4().simple().to_string()[..6]))],
    )
    .await;
    for (classe, eleves) in [
        (
            m.classe_3a,
            vec![(m.tom, 6_000), (m.alix, 14_000), (m.noe, 10_000)],
        ),
        (m.classe_3b, vec![(m.zoe, 16_000)]),
    ] {
        exec(
            &l,
            "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id)
             VALUES ($1, $2, $3, $4, $5, '', $6)",
            vec![u(Uuid::new_v4()), u(m.etab), u(m.annee), u(prof), u(matiere), u(classe)],
        )
        .await;
        let cours: Uuid = sqlx::query_scalar(
            "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND prof_user_id = $2 AND matiere_id = $3 AND classe_id = $4",
        )
        .bind(m.etab)
        .bind(prof)
        .bind(matiere)
        .bind(classe)
        .fetch_one(l.pool_verif())
        .await
        .unwrap();
        let ev = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO eva_evaluation (id, etablissement_id, annee_id, cours_id, date_eval, titre, bareme, coef,
                                         comptage, publication, publiee_le, publiee_par, cree_par)
             VALUES ($1, $2, $3, $4, $5, 'DS 1', 20, 1, 'normal', 'explicite', now(), $6, $6)",
        )
        .bind(ev)
        .bind(m.etab)
        .bind(m.annee)
        .bind(cours)
        .bind(m.annee_debut + Duration::days(1))
        .bind(prof)
        .execute(l.pool_verif())
        .await
        .unwrap();
        for (e, v) in eleves {
            l.ent
                .eva_v1_ecrire_resultat_for_actor(m.etab, prof, "prof", &note(ev, e, v))
                .await
                .unwrap();
        }
    }

    // Moyenne des 3e : (6 + 14 + 10 + 16) / 4 = 11,50. La 3A fait 10,00 ; la 3B (un seul élève) n'est pas citée seule.
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Quelle est la moyenne des 3e ?",
    )
    .await;
    assert_eq!(rep.intention, "moyennes");
    assert!(!rep.refusee, "{}", rep.reponse);
    assert_eq!(rep.donnees["eleves_avec_moyenne"], 4, "{}", rep.reponse);
    assert_eq!(rep.donnees["moyenne"].as_f64(), Some(11.5));
    assert_eq!(rep.donnees["minimum"].as_f64(), Some(6.0));
    assert_eq!(rep.donnees["maximum"].as_f64(), Some(16.0));
    assert!(rep.reponse.contains("11,50"), "{}", rep.reponse);
    let groupes = rep.donnees["groupes"].as_array().unwrap();
    assert_eq!(groupes.len(), 1, "{groupes:?}");
    assert_eq!(
        (
            groupes[0]["libelle"].as_str(),
            groupes[0]["moyenne"].as_f64()
        ),
        (Some("3A"), Some(10.0))
    );
    let repartition: Vec<i64> = rep.donnees["repartition"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["eleves"].as_i64().unwrap())
        .collect();
    assert_eq!(repartition, [1, 0, 1, 1, 1]);
    // La moyenne ne cite aucun nom.
    assert!(!(serde_json::to_string(&rep.donnees).unwrap() + &rep.reponse).contains("Garnier"));
    // Le collège, niveau par niveau : la 3e y figure avec la même moyenne, à côté des élèves notés du labo.
    let college = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Moyenne générale du collège par niveau",
    )
    .await;
    assert!(
        college.donnees["eleves_avec_moyenne"].as_i64().unwrap() > 4,
        "{}",
        college.reponse
    );
    assert!(
        college.donnees["groupes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["libelle"] == "3e" && g["moyenne"].as_f64() == Some(11.5)),
        "{}",
        college.reponse
    );

    // Élèves en difficulté : sous 10 par défaut (Noé, à 10 pile, n'y est pas), sous 8 si on le demande.
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Quels élèves de 3e sont en difficulté ?",
    )
    .await;
    assert_eq!(rep.intention, "eleves_en_difficulte");
    assert_eq!(noms(&rep), ["Tom Garnier"], "{}", rep.reponse);
    assert_eq!(rep.donnees["eleves"][0]["classe"], "3A");
    assert_eq!(rep.donnees["eleves"][0]["moyenne"].as_f64(), Some(6.0));
    assert_eq!(rep.donnees["seuil"], 10);
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Quels élèves de troisième ont une moyenne inférieure à 12 ?",
    )
    .await;
    assert_eq!(noms(&rep), ["Tom Garnier", "Noé Bellamy"]);
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Quels élèves de 3e ont une moyenne inférieure à 5 ?",
    )
    .await;
    assert!(noms(&rep).is_empty());
    assert_eq!(rep.donnees["nb_sous_le_seuil"], 0);

    // Sans le droit de lire les notes : refus (la comptabilité), jamais une moyenne.
    assert!(
        demander(
            &l,
            &m,
            cast.compta.user_id,
            Role::Compta,
            "Quelle est la moyenne des 3e ?"
        )
        .await
        .refusee
    );
    // Un professeur non plus, même pour sa classe : la moyenne générale contient les notes non publiées de ses collègues.
    assert!(
        demander(&l, &m, prof, Role::Prof, "Quelle est la moyenne des 3e ?")
            .await
            .refusee
    );
    assert!(
        demander(
            &l,
            &m,
            prof,
            Role::Prof,
            "Quels élèves de 3e sont en difficulté ?"
        )
        .await
        .refusee
    );
    // Sauf le professeur principal, pour sa classe seulement (comme à la préparation du conseil) : ni une autre classe,
    // ni le niveau, et une classe inconnue se répond comme celle d'autrui.
    exec(
        &l,
        "UPDATE ent_service_enseignement SET professeur_principal = true
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
        vec![u(m.etab), u(prof), u(m.classe_3a)],
    )
    .await;
    let rep = demander(&l, &m, prof, Role::Prof, "Quelle est la moyenne de la 3A ?").await;
    assert!(!rep.refusee, "{}", rep.reponse);
    assert_eq!(
        rep.donnees["moyenne"].as_f64(),
        Some(10.0),
        "{}",
        rep.reponse
    );
    let rep = demander(
        &l,
        &m,
        prof,
        Role::Prof,
        "Quels élèves de la 3A sont en difficulté ?",
    )
    .await;
    assert_eq!(noms(&rep), ["Tom Garnier"], "{}", rep.reponse);
    for q in [
        "Quelle est la moyenne de la 3B ?",
        "Quelle est la moyenne de la 3Z ?",
        "Quelle est la moyenne des 3e ?",
    ] {
        assert!(demander(&l, &m, prof, Role::Prof, q).await.refusee, "{q}");
    }
    // Une demande nominative n'est pas un agrégat déguisé.
    let rep = demander(
        &l,
        &m,
        dir,
        Role::Direction,
        "Donne-moi les notes de Maxime Roussel.",
    )
    .await;
    assert_eq!(rep.intention, "inconnu");
    // Tom est protégé (mesure du socle 2) : il disparaît des listes d'un tiers sans droit sur les dossiers protégés.
    exec(
        &l,
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, niveau, motif_scelle, du, decide_par)
         VALUES ($1, $2, $3, 'renforcee', 'enc:v1:mesure', '2020-01-01', $4)",
        vec![u(Uuid::new_v4()), u(m.etab), u(m.tom), u(cast.direction.user_id)],
    )
    .await;
    let rep = demander(
        &l,
        &m,
        cast.administratif.user_id,
        Role::Administratif,
        "Quels élèves de 3e sont en difficulté ?",
    )
    .await;
    let v: &Value = &rep.donnees;
    assert!(
        !serde_json::to_string(v).unwrap().contains("Garnier"),
        "{}",
        rep.reponse
    );
}
