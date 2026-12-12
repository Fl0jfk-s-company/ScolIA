//! Chargement de la structure contre une base PostgreSQL **locale** de test (`ENT_DATABASE_URL`, nom contenant `test`,
//! `proto` ou `lab`). Sans la variable, le test ne fait rien (comme les tests d'`ent-db` hors CI).

use ent_demo::{ecrire, Jeu, Table};

fn jeu_mini() -> Jeu {
    let t = |s: &str| Table::lire_texte(s).unwrap();
    let mut j = Jeu::default();
    j.tables.insert(
        "01_etablissement".into(),
        t("id;nom;adresse;code_postal;commune\ne1;Collège de test (fictif);1 rue X;99000;Ville\n"),
    );
    j.tables.insert(
        "02_annees_periodes".into(),
        t("id;annee;code;libelle;debut;fin;conseil_de_classe_le\np1;2026-2027;T1;1er trimestre;2026-09-01;2026-11-27;\np2;2026-2027;T2;2e trimestre;2026-11-30;2027-07-03;\n"),
    );
    j.tables.insert(
        "02b_calendrier".into(),
        t("jour;ouvre;periode\n2026-09-01;1;T1\n2027-07-03;0;T3\n"),
    );
    j.tables.insert(
        "05_matieres".into(),
        t("code;libelle\nFR;Français\nMA;Mathématiques\n"),
    );
    j.tables.insert(
        "04_salles".into(),
        t("id;code;libelle;type\ns1;S01;Salle 101;banalisee\ns2;S02;Labo;labo\n"),
    );
    j.tables.insert(
        "07_personnels".into(),
        t("id;prenom;nom;sexe;fonction;profil;employeur;nature_engagement;quotite_pct;matiere\npa;Ad;Min;M;Administrateur;admin;organisme_gestion;salarie_organisme;100;\npp;Jean;Dupont;M;Professeur · Français;prof;etat;enseignant_contractuel;100;FR\n"),
    );
    j.tables.insert(
        "03_classes".into(),
        t("id;code;niveau\nc1;6A;6e\nc2;2NDA;2nde\n"),
    );
    j.tables.insert(
        "14_comptes".into(),
        t("id;courriel;profil;type_sujet;sujet_id;mot_de_passe_demo\na1;admin@demo.scolia.invalid;admin;personnel;pa;DemoScolia!2026\na2;prof1@demo.scolia.invalid;prof;personnel;pp;DemoScolia!2026\n"),
    );
    j
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_structure_se_charge_une_fois_dans_une_base_vide() {
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        eprintln!("SKIP : ENT_DATABASE_URL absent");
        return;
    };
    ent_demo::exiger_base_locale(&url, None, None).expect("base locale uniquement");
    let ent = ent_db::PgEnt::connect(&url).await.expect("connexion");
    ent.migrate().await.expect("migrations");

    let jeu = jeu_mini();
    // Base de test réutilisée : un chargement déjà fait par un essai précédent n'est pas une erreur.
    match ecrire::charger_structure(&ent, &jeu).await {
        Ok(r) => {
            assert_eq!(r.matieres.len(), 2);
            assert_eq!(r.classes.len(), 2);
            ecrire::charger_periodes_et_calendrier(&ent, &jeu, &r)
                .await
                .expect("périodes et calendrier");
            let salles = ecrire::charger_salles(&ent, &jeu, &r)
                .await
                .expect("salles");
            assert_eq!(salles.len(), 2);
            let agents = ecrire::charger_personnels(&ent, &jeu, &r)
                .await
                .expect("personnels");
            assert_eq!(
                agents.len(),
                1,
                "l'administrateur existe déjà, un professeur est créé"
            );
        }
        Err(e) => assert_eq!(e, ent_demo::ErreurDemo::DejaCharge),
    }

    // Un second chargement s'arrête net : aucun établissement dupliqué, aucune écriture partielle.
    let second = ecrire::charger_structure(&ent, &jeu).await;
    assert_eq!(second.unwrap_err(), ent_demo::ErreurDemo::DejaCharge);
}
