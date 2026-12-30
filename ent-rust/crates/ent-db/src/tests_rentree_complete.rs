//! Rentrée jouée sur une base neuve : ce qui cassait. Contre la base locale de labo ; sans
//! `ENT_DATABASE_URL`, les scénarios sont ignorés. Chaque test crée son propre établissement.

use super::*;
use ent_types::personnels::{CreerAgentBody, ImportPersonnelBody, PersonneAgentBody};
use uuid::Uuid;

const MDP: &str = "MotDePasse-Rentree-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> (Uuid, String) {
    let garde = crate::migrate::garde_rejeu_partagee(ent.pool_verif()).await;
    let email = format!("rentree-{role}-{}@ent.local", Uuid::new_v4().simple());
    let id = ent
        .register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id;
    garde.liberer().await;
    (id, email)
}

/// L'UAI saisie à la création vaut pour le contrôle des fichiers, même sans site renseigné.
#[tokio::test]
async fn l_uai_de_l_etablissement_suffit_au_controle_des_fichiers() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (dir, _) = compte(&ent, etab, "direction").await;
    let uai = format!("{:07}Z", etab.as_u128() % 10_000_000);
    sqlx::query("INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel, uai) VALUES ($1, 'Collège', $2)")
        .bind(etab)
        .bind(&uai)
        .execute(ent.pool())
        .await
        .unwrap();
    let (uais, _) = ent
        .contexte_import_siecle_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(uais, vec![uai]);
}

/// Un agent sans adresse (import STS-web) ne fait plus tomber le tableau du personnel : sa fiche
/// reçoit l'adresse ; deux homonymes sans adresse restent « à vérifier ».
#[tokio::test]
async fn le_tableau_du_personnel_complete_les_fiches_sans_adresse() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (dir, _) = compte(&ent, etab, "direction").await;
    for (nom, prenom, confirmer) in [
        ("Müller", "Zoé", false),
        ("Homonyme", "Sam", false),
        ("Homonyme", "Sam", true),
        ("Prise", "Lou", false),
    ] {
        let corps = CreerAgentBody {
            personne: Some(PersonneAgentBody {
                nom: nom.into(),
                prenom: Some(prenom.into()),
                ..Default::default()
            }),
            confirmer_nouvelle: confirmer,
            ..Default::default()
        };
        ent.creer_agent_for_actor(etab, dir, "direction", &corps)
            .await
            .expect("agent sans adresse");
    }
    let suffixe = etab.simple().to_string();
    // Un parent porte déjà l'adresse du troisième agent : la fiche n'est pas complétée d'office.
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, email) VALUES (gen_random_uuid(), $1, 'Parent', $2)")
        .bind(etab)
        .bind(format!("parent-{suffixe}@ent.local"))
        .execute(ent.pool())
        .await
        .unwrap();
    let corps = |appliquer| {
        ImportPersonnelBody {
        contenu: format!(
            "Nom;Prénom;Courriel;Fonction;Matricule\nMuller;Zoe;zoe-{suffixe}@ent.local;Professeure;M-7\nHomonyme;Sam;sam-{suffixe}@ent.local;;\nPrise;Lou;parent-{suffixe}@ent.local;;\n"
        ),
        appliquer,
        du: None,
        nature: Some("salarie_organisme".into()),
        employeur_type: Some("organisme_gestion".into()),
    }
    };
    let apercu = ent
        .importer_personnel_for_actor(etab, dir, "direction", &corps(false))
        .await
        .unwrap();
    let statuts: Vec<&str> = apercu.lignes.iter().map(|l| l.statut.as_str()).collect();
    assert_eq!(
        statuts,
        ["a_completer", "a_verifier", "a_verifier"],
        "{:?}",
        apercu.lignes
    );
    let fait = ent
        .importer_personnel_for_actor(etab, dir, "direction", &corps(true))
        .await
        .unwrap();
    assert_eq!(
        (fait.completes, fait.crees, fait.a_verifier),
        (1, 0, 2),
        "{:?}",
        fait.lignes
    );
    // Celui de la direction vient de son compte : seule la fiche complétée est comptée.
    let engages: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_agent_engagement g
           JOIN ent_agent a ON a.etablissement_id = g.etablissement_id AND a.id = g.agent_id
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE g.etablissement_id = $1 AND p.nom = 'Müller' AND g.nature = 'salarie_organisme'",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        engages, 1,
        "la fiche complétée reçoit l'engagement choisi : {:?}",
        fait.lignes
    );
    let matricules: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_agent WHERE etablissement_id = $1 AND matricule_interne = 'M-7'",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        matricules, 1,
        "le matricule suit la fiche complétée : {:?}",
        fait.lignes
    );
    let rejeu = ent
        .importer_personnel_for_actor(etab, dir, "direction", &corps(true))
        .await
        .unwrap();
    assert_eq!(rejeu.lignes[0].statut, "deja_present");
}

/// L'emploi du temps : une classe inconnue est refusée avec sa ligne, une marque d'ordre des octets
/// ne masque plus le titre, et les créneaux d'une année close ne bloquent pas la suivante.
#[tokio::test]
async fn l_emploi_du_temps_d_une_annee_close_ne_bloque_pas_la_suivante() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (dir, _) = compte(&ent, etab, "direction").await;
    let (prof_id, prof) = compte(&ent, etab, "prof").await;
    ent.referentiel_assurer_annee(etab, domain_eleve::horloge::jour_paris())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau)
         SELECT gen_random_uuid(), $1, id, '6A', '6A', '6e' FROM ent_annee_scolaire
          WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    let eleve = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, created_at, updated_at)
         VALUES ($1, $2, 'Nom', 'Prenom', 'actif', '6A', now(), now())",
    )
    .bind(eleve)
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    let fichier = |classe: &str| {
        format!("\u{feff}Classe;Matière;Enseignant;Jour;Début;Fin\n{classe};Maths;{prof};Lundi;08h00;09h00\n")
    };
    let inconnue = ent
        .importer_edt_csv_format_for_actor(etab, "direction", dir, &fichier("6 A"), true, "pronote")
        .await
        .expect_err("classe inconnue");
    assert!(inconnue.to_string().contains("6 A"), "{inconnue}");
    sqlx::query(
        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle)
         VALUES (gen_random_uuid(), $1, 'MAT', 'MATHS')",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, matiere_id, classe_id, ouvert_le, source)
         SELECT gen_random_uuid(), $1, cl.annee_id, 'MATHS', m.id, cl.id, a.date_debut, 'saisie'
           FROM ent_classe cl
           JOIN ent_annee_scolaire a ON a.id = cl.annee_id
           JOIN ent_matiere m ON m.etablissement_id = cl.etablissement_id
          WHERE cl.etablissement_id = $1 AND cl.code = '6A'",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    ent.importer_edt_csv_format_for_actor(etab, "direction", dir, &fichier("6A"), false, "pronote")
        .await
        .expect("import");
    let lies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_creneau WHERE etablissement_id = $1 AND cours_id IS NOT NULL",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        lies, 1,
        "le créneau importé est rattaché au cours de la classe"
    );
    let encore = ent
        .importer_edt_csv_format_for_actor(etab, "direction", dir, &fichier("6A"), true, "pronote")
        .await
        .expect("aperçu");
    assert!(
        encore.conflicts.is_empty(),
        "le même fichier redéposé n'est pas un conflit"
    );
    assert_eq!((encore.lines, encore.deja_presents), (1, 1));
    let decale = fichier("6A").replace("08h00;09h00", "08h30;09h30");
    let corrige = ent
        .importer_edt_csv_format_for_actor(etab, "direction", dir, &decale, true, "pronote")
        .await
        .expect("aperçu");
    assert!(
        !corrige.conflicts.is_empty() && !corrige.messages.is_empty(),
        "même année : le double est signalé"
    );
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert!(ent.prof_suit_eleve(etab, prof_id, eleve).await.unwrap());
    sqlx::query("UPDATE ent_annee_scolaire SET cloturee_le = now() WHERE etablissement_id = $1 AND courante")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent.edt.list_all(etab).await.unwrap().is_empty());
    assert!(
        !ent.prof_suit_eleve(etab, prof_id, eleve).await.unwrap(),
        "plus d'accès par l'ancien emploi du temps"
    );
    // L'année close garde son plan : seules les autres années ne la voient plus.
    let relus: i64 = sqlx::query_scalar(concat!(
        "SELECT count(*) FROM ",
        ent_db_noyau::creneaux_courants!("$2"),
        " c WHERE c.etablissement_id = $1"
    ))
    .bind(etab)
    .bind(annee)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(relus, 1);
}

/// Un élève déjà connu reçoit le régime du fichier s'il n'en a pas ; un régime saisi est gardé.
#[tokio::test]
async fn le_reimport_complete_le_regime_sans_ecraser() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (dir, _) = compte(&ent, etab, "direction").await;
    let importer = |contenu: &str| {
        let corps = ent_types::inscriptions::ImportBody {
            nom_fichier: "regime.csv".into(),
            contenu: contenu.to_string(),
            tous_responsables_legaux: false,
        };
        let ent = &ent;
        async move {
            let lot = ent
                .previsualiser_import_for_actor(etab, dir, "direction", &corps)
                .await
                .unwrap();
            ent.appliquer_import_for_actor(etab, dir, "direction", lot.id)
                .await
                .unwrap();
        }
    };
    importer("nom;prenom;date_naissance;regime\nUn;Ada;03/04/2014;\nDeux;Bo;04/05/2014;externe\n")
        .await;
    importer(
        "nom;prenom;date_naissance;regime\nUn;Ada;03/04/2014;interne\nDeux;Bo;04/05/2014;interne\n",
    )
    .await;
    let regimes: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT nom, regime FROM ent_eleve WHERE etablissement_id = $1 ORDER BY nom",
    )
    .bind(etab)
    .fetch_all(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        regimes,
        [
            ("Deux".to_string(), Some("externe".to_string())),
            ("Un".to_string(), Some("interne".to_string())),
        ]
    );
}

/// Un export SIECLE qui ne liste plus un élève actif le signale, sans rien changer.
#[tokio::test]
async fn l_export_siecle_signale_les_eleves_absents() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (dir, _) = compte(&ent, etab, "direction").await;
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at)
         VALUES (gen_random_uuid(), $1, 'Parti', 'Sam', 'actif', now(), now())",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    let lot = |nom: &str| {
        let corps = ent_types::inscriptions::ImportBody {
            nom_fichier: nom.to_string(),
            contenu: "nom;prenom;date_naissance\nUn;Ada;03/04/2014\n".to_string(),
            tous_responsables_legaux: false,
        };
        let ent = &ent;
        async move {
            ent.previsualiser_import_for_actor(etab, dir, "direction", &corps)
                .await
                .unwrap()
                .avertissements
        }
    };
    let signales = lot("ElevesSansAdresses.xml").await;
    assert!(
        signales.iter().any(|a| a.contains("Parti Sam")),
        "{signales:?}"
    );
    assert!(!lot("tableau.csv")
        .await
        .iter()
        .any(|a| a.contains("Parti Sam")));
}
