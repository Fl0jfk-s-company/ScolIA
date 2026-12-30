//! Épreuves de l'import CSV `scolia_eleves_v1` sur des fichiers fictifs.
//!
//! Les tests de la première partie sont sans base ; ceux de la seconde utilisent la base locale de
//! labo (ignorés sans `ENT_DATABASE_URL`). Les tests marqués « DÉFAUT » décrivent le comportement
//! attendu : ils échouent tant que `imports.rs` n'est pas corrigé.

use crate::imports::{decouper_ligne, lire_csv, lire_date, valider_ligne, LIGNES_MAX, TAILLE_MAX};
use crate::tests_inscriptions::{adm, compter, labo};
use crate::PgEnt;
use ent_types::inscriptions::{ImportBody, LotImportDto};
use std::collections::BTreeMap;
use uuid::Uuid;

const E: &str = "nom;prenom;date_naissance";

fn une_ligne(csv: &str) -> BTreeMap<String, String> {
    let mut l = lire_csv(csv).expect("lecture");
    assert_eq!(l.len(), 1, "une seule ligne de données attendue : {l:?}");
    l.remove(0).1
}

fn val<'a>(m: &'a BTreeMap<String, String>, k: &str) -> Option<&'a str> {
    m.get(k).map(String::as_str)
}

// -- Comportements conformes ---------------------------------------------------------------

#[test]
fn bom_crlf_accents_et_colonnes_dans_le_desordre() {
    let m = une_ligne("\u{feff}Date_Naissance;PRENOM;nom\r\n03/02/2014;Chloé;Lefèvre-Œuf\r\n");
    assert_eq!(val(&m, "nom"), Some("Lefèvre-Œuf"));
    assert_eq!(val(&m, "prenom"), Some("Chloé"));
    assert_eq!(val(&m, "date_naissance"), Some("03/02/2014"));
}

#[test]
fn guillemets_parasites_sur_deux_lignes_refuses() {
    let csv = format!("{E};resp1_nom\nA;B;01/02/2014;\"Dupont\nC;D;01/02/2014;Martin\"\n");
    assert!(
        lire_csv(&csv).is_err(),
        "une ligne serait absorbée sans rejet"
    );
}

#[test]
fn guillemets_et_point_virgule_dans_un_champ() {
    let m = une_ligne(&format!(
        "{E}\n\"Du;pont\";\"Jean \"\"JJ\"\"\";01/02/2014\n"
    ));
    assert_eq!(val(&m, "nom"), Some("Du;pont"));
    assert_eq!(val(&m, "prenom"), Some("Jean \"JJ\""));
}

#[test]
fn virgule_ou_tabulation_refusees_en_bloc() {
    assert!(lire_csv("nom,prenom,date_naissance\nA,B,01/02/2014\n").is_err());
    assert!(lire_csv("nom\tprenom\tdate_naissance\nA\tB\t01/02/2014\n").is_err());
}

#[test]
fn colonnes_manquantes_inconnues_et_ligne_courte() {
    assert!(lire_csv("nom;prenom\nA;B\n").is_err());
    assert!(lire_csv("nom;prenom;date_naissance;photo\nA;B;01/02/2014;x\n").is_err());
    let m = une_ligne("nom;prenom;date_naissance;classe\nA;B\n");
    assert!(valider_ligne(&m)
        .1
        .iter()
        .any(|x| x.contains("date de naissance")));
}

#[test]
fn limites_de_taille() {
    let trop = "A;B;01/02/2014\n".repeat(LIGNES_MAX + 1);
    assert!(lire_csv(&format!("{E}\n{trop}")).is_err());
    let juste = "A;B;01/02/2014\n".repeat(LIGNES_MAX);
    assert_eq!(
        lire_csv(&format!("{E}\n{juste}")).unwrap().len(),
        LIGNES_MAX
    );
    assert!(lire_csv(&"x".repeat(TAILLE_MAX + 1)).is_err());
    assert!(lire_csv(&format!("{E}\n{};B;01/02/2014\n", "é".repeat(4001))).is_err());
}

#[test]
fn dates_francaises_et_iso() {
    let attendu = chrono::NaiveDate::from_ymd_opt(2014, 4, 1);
    assert_eq!(lire_date("01/04/2014"), attendu);
    assert_eq!(lire_date("1/4/2014"), attendu);
    assert_eq!(lire_date("2014-04-01"), attendu);
    assert_eq!(lire_date("31/02/2014"), None);
}

// -- DÉFAUTS (sans base) --------------------------------------------------------------------

#[test]
fn defaut_annee_sur_deux_chiffres_refusee() {
    assert_eq!(lire_date("01/04/14"), None, "lu comme l'an 14");
}

#[test]
fn defaut_retour_a_la_ligne_dans_un_champ_entre_guillemets() {
    let m = une_ligne("nom;prenom;date_naissance;classe\n\"Dupont\nMartin\";Léa;01/02/2014;6A\n");
    assert_eq!(val(&m, "prenom"), Some("Léa"));
    assert_eq!(val(&m, "classe"), Some("6A"));
}

#[test]
fn defaut_guillemet_au_milieu_d_un_champ() {
    assert_eq!(
        decouper_ligne(r#"L"Hote;Paul;x"#),
        vec!["L\"Hote", "Paul", "x"]
    );
}

#[test]
fn defaut_lignes_de_separateurs_ignorees() {
    let l = lire_csv(&format!("{E}\nA;B;01/02/2014\n;;\n;;\n")).unwrap();
    assert_eq!(l.len(), 1, "{l:?}");
}

#[test]
fn defaut_colonne_vide_en_fin_d_en_tete() {
    let r = lire_csv(&format!("{E};\nA;B;01/02/2014;\n"));
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn defaut_valeurs_en_trop_refusees() {
    let r = lire_csv("nom;prenom;date_naissance;classe\nA;B;01/02/2014;6A;interne\n");
    assert!(r.is_err(), "valeur perdue sans rien dire : {r:?}");
}

#[test]
fn defaut_colonne_en_double_refusee() {
    let r = lire_csv("nom;prenom;date_naissance;nom\nDupont;B;01/02/2014;Martin\n");
    assert!(r.is_err(), "{r:?}");
}

#[test]
fn defaut_responsable_trop_long_ou_sans_nom_rejete() {
    let long = "x".repeat(121);
    for (col, v) in [
        ("resp1_nom", long.clone()),
        (
            "resp1_telephone",
            "06 12 34 56 78 / 07 12 34 56 78 / 01 23 45".to_string(),
        ),
    ] {
        let mut m = une_ligne(&format!("{E}\nA;B;01/02/2014\n"));
        m.insert("resp1_nom".into(), "C".into());
        m.insert(col.into(), v);
        assert!(!valider_ligne(&m).1.is_empty(), "{col}");
    }
    let m = une_ligne(&format!("{E};resp1_telephone\nA;B;01/02/2014;0612345678\n"));
    assert!(
        !valider_ligne(&m).1.is_empty(),
        "téléphone sans nom perdu sans rien dire"
    );
}

// -- Contre la base de labo -----------------------------------------------------------------

async fn apercu(ent: &PgEnt, etab: Uuid, a: Uuid, role: &str, contenu: String) -> LotImportDto {
    ent.previsualiser_import_for_actor(
        etab,
        a,
        role,
        &ImportBody {
            nom_fichier: "epreuve.csv".into(),
            contenu,
            tous_responsables_legaux: false,
        },
    )
    .await
    .expect("aperçu")
}

fn ine() -> String {
    Uuid::new_v4().simple().to_string()[..11].to_uppercase()
}

/// Importe un premier fichier (avec application), puis prévisualise le second.
async fn rejouer(premier: String, second: String) -> Option<LotImportDto> {
    let (ent, c) = labo().await?;
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let lot = apercu(&ent, etab, a, ar, premier).await;
    assert_eq!(lot.nb_a_creer, 1, "{:?}", lot.lignes);
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .expect("application");
    Some(apercu(&ent, etab, a, ar, second).await)
}

#[tokio::test]
async fn defaut_reimport_en_majuscules_accentuees_avec_ine() {
    let i = ine();
    let Some(lot) = rejouer(
        format!("{E};ine\nLefèvre;Léa;01/04/2014;{i}\n"),
        format!("{E};ine\nLEFÈVRE;LÉA;01/04/2014;{i}\n"),
    )
    .await
    else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    assert_eq!(lot.nb_existantes, 1, "{:?}", lot.lignes);
}

#[tokio::test]
async fn defaut_accents_decomposes_ne_creent_pas_de_doublon() {
    let Some(lot) = rejouer(
        format!("{E}\nDupont;L\u{e9}a;01/04/2014\n"),
        format!("{E}\nDupont;Le\u{301}a;01/04/2014\n"),
    )
    .await
    else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    assert_eq!(lot.nb_existantes, 1, "{:?}", lot.lignes);
}

#[tokio::test]
async fn defaut_homonyme_avec_un_autre_ine_n_est_pas_dit_existant() {
    let (i, j) = (ine(), ine());
    let Some(lot) = rejouer(
        format!("{E};ine\nMartin;Tom;01/04/2014;{i}\n"),
        format!("{E};ine\nMartin;Tom;01/04/2014;{j}\n"),
    )
    .await
    else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    assert_eq!(lot.nb_existantes, 0, "{:?}", lot.lignes);
    assert_eq!(
        lot.nb_rejets, 1,
        "à vérifier par une personne : {:?}",
        lot.lignes
    );
}

#[tokio::test]
async fn defaut_meme_eleve_avec_et_sans_ine_est_un_doublon_du_fichier() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (a, ar) = adm(&c);
    let csv = format!(
        "{E};ine\nDurand;Zoé;01/04/2014;{}\nDurand;Zoé;01/04/2014;\n",
        ine()
    );
    let lot = apercu(&ent, c.etablissement_id, a, ar, csv).await;
    assert_eq!((lot.nb_a_creer, lot.nb_rejets), (1, 1), "{:?}", lot.lignes);
}

#[tokio::test]
async fn defaut_nom_de_responsable_trop_long_ne_bloque_pas_tout_le_lot() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let long = "x".repeat(121);
    let csv = format!("{E};resp1_nom\nBon;Un;01/04/2014;Bon\nMauvais;Deux;01/04/2014;{long}\n");
    let lot = apercu(&ent, etab, a, ar, csv).await;
    let r = ent.appliquer_import_for_actor(etab, a, ar, lot.id).await;
    assert!(r.is_ok(), "tout le lot est annulé : {r:?}");
    assert_eq!((lot.nb_a_creer, lot.nb_rejets), (1, 1), "{:?}", lot.lignes);
}

#[tokio::test]
async fn defaut_meme_responsable_saisi_deux_fois_ne_bloque_pas_tout_le_lot() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let m = format!("molly-{}@exemple.test", Uuid::new_v4().simple());
    let csv = format!(
        "{E};resp1_nom;resp1_email;resp2_nom;resp2_email\n\
Roux;Un;01/04/2014;Roux;{m};;\n\
Roux;Deux;01/04/2012;Roux;{m};Roux;{m}\n"
    );
    let lot = apercu(&ent, etab, a, ar, csv).await;
    let r = ent.appliquer_import_for_actor(etab, a, ar, lot.id).await;
    assert!(r.is_ok(), "tout le lot est annulé : {r:?}");
}

/// Mesure, à lancer à la main (`--ignored --nocapture`) : durée d'un lot au plafond.
#[tokio::test]
#[ignore = "mesure de performance"]
async fn mesure_lot_de_5000_lignes() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let mut csv = format!("{E};resp1_nom;resp1_email\n");
    for n in 0..LIGNES_MAX {
        csv.push_str(&format!(
            "Nom{n};Prenom{n};01/04/2014;Resp{n};r{n}@exemple.test\n"
        ));
    }
    let t = std::time::Instant::now();
    let lot = apercu(&ent, etab, a, ar, csv).await;
    eprintln!("aperçu : {:?}", t.elapsed());
    let t = std::time::Instant::now();
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .expect("application");
    eprintln!("application : {:?}", t.elapsed());
    let n = compter(
        &ent,
        "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1",
        etab,
    )
    .await;
    assert!(n >= 5000);
}

/// Un élève importé d'un fichier est déjà scolarisé : ce n'est pas un « nouvel arrivant ».
#[tokio::test]
async fn un_eleve_importe_n_est_pas_un_nouvel_arrivant() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let i = ine();
    let lot = apercu(
        &ent,
        etab,
        a,
        ar,
        format!("{E};ine\nReprise;Zoé;01/04/2014;{i}\n"),
    )
    .await;
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .expect("application");
    let motif: String = sqlx::query_scalar(
        "SELECT s.motif_entree FROM ent_eleve_scolarisation s
           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
          WHERE e.etablissement_id = $1 AND e.ine = $2",
    )
    .bind(etab)
    .bind(&i)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(motif, "reprise");
}
