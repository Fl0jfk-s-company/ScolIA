use super::*;

#[test]
fn garde_base_locale() {
    let ok = |u, s, e| exiger_base_locale(u, s, e).is_ok();
    assert!(ok("postgres://ent@127.0.0.1:5432/ent", None, None));
    assert!(ok("postgres://u:p@localhost/ent", None, Some("test")));
    assert!(ok("postgres://u@[::1]:5432/x", None, None));
    assert!(
        ok("postgres://u@db.scaleway.example/lab", Some("lab"), None),
        "labo explicite"
    );
    assert!(!ok("postgres://u@db.scaleway.example/ent", None, None));
    assert!(
        !ok("postgres://u@127.0.0.1/ent", Some("production"), None),
        "production refusée même en local"
    );
    assert!(!ok("postgres://u@127.0.0.1/ent", Some("lab"), Some("prod")));
    assert!(!ok("pas une url", None, None));
    // Le piège classique : un hôte distant dont le chemin ou l'identifiant évoque localhost.
    assert!(!ok("postgres://localhost@evil.example/ent", None, None));
    assert!(!ok("postgres://evil.example/localhost", None, None));
}

fn jeu_mini() -> Jeu {
    let t = |s: &str| Table::lire_texte(s).unwrap();
    let mut j = Jeu::default();
    j.tables
        .insert("03_classes".into(), t("id;code\nc1;6A\nc2;6B\n"));
    j.tables
        .insert("09_foyers".into(), t("id;nom\nf1;Durand\n"));
    j.tables
        .insert("10_responsables".into(), t("id;nom\nr1;Durand\n"));
    j.tables.insert(
        "11_eleves".into(),
        t("id;prenom;classe;foyer_id\ne1;Léa;6A;f1\ne2;Tom;6B;f1\n"),
    );
    j.tables.insert(
        "12_liens_responsables".into(),
        t("eleve_id;responsable_id\ne1;r1\ne2;r1\n"),
    );
    j.manifeste = serde_json::json!({
        "11_eleves": { "colonnes": ["id", "prenom", "classe", "foyer_id"], "lignes": 2 },
        "03_classes": { "colonnes": ["id", "code"], "lignes": 2 }
    });
    j
}

#[test]
fn jeu_sain() {
    assert_eq!(controler(&jeu_mini()), Vec::<String>::new());
}

#[test]
fn anomalies_detectees() {
    let mut j = jeu_mini();
    j.tables.insert(
        "11_eleves".into(),
        Table::lire_texte("id;prenom;classe;foyer_id\ne1;Léa;6A;f1\ne1;Tom;5Z;fX\n").unwrap(),
    );
    j.tables.insert(
        "12_liens_responsables".into(),
        Table::lire_texte("eleve_id;responsable_id\neX;r1\n").unwrap(),
    );
    let a = controler(&j).join("\n");
    for attendu in [
        "11_eleves.id : 1 doublon",
        "11_eleves.foyer_id : 1 valeur",
        "12_liens_responsables.eleve_id : 1",
        "classe inconnue",
    ] {
        assert!(a.contains(attendu), "{attendu} absent de :\n{a}");
    }
    let mut j = jeu_mini();
    j.manifeste["11_eleves"]["lignes"] = serde_json::json!(5);
    j.manifeste["99_fantome"] = serde_json::json!({ "colonnes": [], "lignes": 0 });
    let a = controler(&j).join("\n");
    assert!(
        a.contains("2 lignes, 5 annoncées") && a.contains("99_fantome : fichier absent"),
        "{a}"
    );
}

#[test]
fn csv_guillemets_et_point_virgule() {
    let t = Table::lire_texte("a;b\n\"x;y\";\"il dit \"\"oui\"\"\"\n").unwrap();
    assert_eq!(t.lignes[0], vec!["x;y", "il dit \"oui\""]);
}

fn jeu_calendrier() -> Jeu {
    let t = |s: &str| Table::lire_texte(s).unwrap();
    let mut j = Jeu::default();
    j.tables.insert(
        "02_annees_periodes".into(),
        t(
            "id;annee;code;libelle;debut;fin;conseil_de_classe_le;etat\n\
           a;2026-2027;T1;1er;2026-09-01;2026-11-27;2026-12-08;close\n\
           b;2026-2027;T2;2e;2026-11-30;2027-03-05;2027-03-16;en_cours\n\
           c;2026-2027;T3;3e;2027-03-08;2027-07-03;;a_venir\n",
        ),
    );
    // Une semaine de vacances (lundi 19 → vendredi 23 octobre) et un férié isolé (mercredi 11 novembre).
    let mut cal = String::from("jour;ouvre;periode\n");
    for j in 19..=25 {
        cal.push_str(&format!("2026-10-{j};0;T1\n"));
    }
    cal.push_str("2026-11-11;0;T1\n2026-11-12;1;T1\n");
    j.tables.insert("02b_calendrier".into(), t(&cal));
    j
}

#[test]
fn periodes_sans_trou_ni_chevauchement() {
    use chrono::NaiveDate;
    let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
    let p = ecrire::periodes_contigues(&jeu_calendrier(), d(2026, 9, 1), d(2027, 7, 3)).unwrap();
    assert_eq!(p.len(), 3);
    assert_eq!(p[0].date_debut, d(2026, 9, 1));
    assert_eq!(
        p[0].date_fin,
        d(2026, 11, 29),
        "T1 court jusqu'à la veille de T2"
    );
    assert_eq!(p[1].date_debut, d(2026, 11, 30));
    assert_eq!(p[2].date_fin, d(2027, 7, 3));
    assert_eq!(p[2].date_conseil, None, "conseil absent du fichier");
    assert!(p
        .windows(2)
        .all(|w| w[1].date_debut == w[0].date_fin + chrono::Duration::days(1)));
}

#[test]
fn seules_les_semaines_de_vacances_sont_declarees() {
    use chrono::NaiveDate;
    let v = ecrire::vacances_du_calendrier(&jeu_calendrier()).unwrap();
    let d = |m, j| NaiveDate::from_ymd_opt(2026, m, j).unwrap();
    assert_eq!(
        v,
        vec![(d(10, 19), d(10, 23))],
        "le férié isolé n'est pas une vacance"
    );
}

#[test]
fn fonctions_et_profils_du_jeu() {
    use ecrire::{fonction_de, nature_de, profil_acces};
    assert_eq!(fonction_de("Cheffe d'établissement"), "chef_etablissement");
    assert_eq!(fonction_de("Directrice adjointe (lycée)"), "adjoint");
    assert_eq!(fonction_de("Professeur · Anglais LV1"), "enseignant");
    assert_eq!(fonction_de("Chef de cuisine"), "chef_cuisine");
    assert_eq!(fonction_de("Aide de cuisine"), "agent_restauration");
    assert_eq!(
        fonction_de("Secrétaire de direction"),
        "secretaire_direction"
    );
    assert_eq!(fonction_de("Secrétaire scolarité"), "secretaire_scolarite");
    assert_eq!(fonction_de("Assistante d'éducation"), "aed");
    assert_eq!(fonction_de("Accueil"), "agent_accueil");
    assert_eq!(
        fonction_de("Déléguée à la protection des données (externe)"),
        "a_preciser"
    );
    assert_eq!(nature_de("enseignant_contractuel"), "maitre_contractuel");
    assert_eq!(nature_de("aed"), "aed");
    assert_eq!(profil_acces("agent"), "personnel");
    assert_eq!(profil_acces("vie_scolaire"), "vie_scolaire");
}
