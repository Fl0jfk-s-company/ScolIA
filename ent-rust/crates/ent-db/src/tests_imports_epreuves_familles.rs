//! Épreuves des familles dans les imports d'élèves (`scolia_eleves_v1` et SIECLE), sur des
//! cas fictifs, contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, les
//! scénarios sont ignorés.
//!
//! `DÉFAUT` : le test décrit le comportement attendu et échoue sur le code actuel.
//! `CHOIX` : le test fige le comportement actuel, qui relève d'un choix produit à confirmer.

use super::*;
use crate::tests_inscriptions::{adm, compter, dir, labo};
use ent_types::inscriptions::{ImportBody, LotImportDto};
use uuid::Uuid;

const ENTETE: &str = "nom;prenom;date_naissance;resp1_nom;resp1_prenom;resp1_email;resp1_lien;resp1_legal;resp2_nom;resp2_prenom;resp2_email;resp2_lien;resp2_legal\n";

#[derive(sqlx::FromRow, Debug, Clone, PartialEq, Eq)]
struct Lien {
    lien_id: Uuid,
    personne_id: Uuid,
    foyer_id: Option<Uuid>,
    prenom: Option<String>,
    autorite_parentale: bool,
    peut_voir_notes: bool,
    peut_voir_vs: bool,
    peut_justifier_absence: bool,
    peut_autoriser_sorties: bool,
    est_payeur: bool,
    part_paiement: Option<i16>,
    suspendu: bool,
}

fn suffixe() -> String {
    Uuid::new_v4().simple().to_string()[..6].to_string()
}

async fn previsualiser(ent: &PgEnt, c: &LaboCast, contenu: &str, tous: bool) -> LotImportDto {
    let (a, ar) = adm(c);
    ent.previsualiser_import_for_actor(
        c.etablissement_id,
        a,
        ar,
        &ImportBody {
            nom_fichier: "familles.csv".into(),
            contenu: contenu.into(),
            tous_responsables_legaux: tous,
        },
    )
    .await
    .unwrap()
}

async fn importer(ent: &PgEnt, c: &LaboCast, lignes: &str) -> LotImportDto {
    let lot = previsualiser(ent, c, &format!("{ENTETE}{lignes}"), false).await;
    let (a, ar) = adm(c);
    ent.appliquer_import_for_actor(c.etablissement_id, a, ar, lot.id)
        .await
        .unwrap()
}

async fn liens(ent: &PgEnt, etab: Uuid, nom: &str, prenom: &str) -> Vec<Lien> {
    sqlx::query_as(
        "SELECT l.id AS lien_id, l.personne_id, l.foyer_id, p.prenom, l.autorite_parentale,
                l.peut_voir_notes, l.peut_voir_vs, l.peut_justifier_absence, l.peut_autoriser_sorties,
                l.est_payeur, l.part_paiement, (l.suspendu_le IS NOT NULL) AS suspendu
           FROM ent_eleve_lien l
           JOIN ent_eleve e ON e.id = l.eleve_id AND e.etablissement_id = l.etablissement_id
           JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
          WHERE l.etablissement_id = $1 AND e.nom = $2 AND e.prenom = $3
          ORDER BY p.prenom, p.id",
    )
    .bind(etab)
    .bind(nom)
    .bind(prenom)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

fn de<'a>(l: &'a [Lien], prenom: &str) -> &'a Lien {
    l.iter()
        .find(|x| x.prenom.as_deref() == Some(prenom))
        .unwrap_or_else(|| panic!("aucun lien pour {prenom} : {l:?}"))
}

fn aucun_droit(l: &Lien) -> bool {
    !l.autorite_parentale
        && !l.peut_voir_notes
        && !l.peut_voir_vs
        && !l.peut_justifier_absence
        && !l.peut_autoriser_sorties
        && !l.est_payeur
}

const ELEVES: &str = "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1";
const PERSONNES: &str =
    "SELECT count(*) FROM ent_personne WHERE etablissement_id = $1 AND source = 'reprise'";
const LIENS: &str = "SELECT count(*) FROM ent_eleve_lien WHERE etablissement_id = $1";

#[tokio::test]
async fn fratrie_memes_responsables_dans_le_fichier_puis_plus_tard() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let avant = compter(&ent, PERSONNES, etab).await;
    let parents = format!(
        "Morel;Anne;anne-{s}@exemple.test;mere;oui;Morel;Paul;paul-{s}@exemple.test;pere;oui"
    );
    importer(
        &ent,
        &c,
        &format!("Morel{s};Léa;01/04/2014;{parents}\nMorel{s};Tom;01/04/2015;{parents}\n"),
    )
    .await;
    // Lot suivant, e-mail en majuscules : mêmes fiches.
    let majuscules = format!(
        "MOREL;ANNE;ANNE-{s}@EXEMPLE.TEST;mere;oui;Morel;Paul;paul-{s}@exemple.test;pere;oui"
    );
    importer(&ent, &c, &format!("Morel{s};Zoé;01/04/2016;{majuscules}\n")).await;
    let nom = format!("Morel{s}");
    let (lea, tom, zoe) = (
        liens(&ent, etab, &nom, "Léa").await,
        liens(&ent, etab, &nom, "Tom").await,
        liens(&ent, etab, &nom, "Zoé").await,
    );
    for enfant in [&tom, &zoe] {
        assert_eq!(de(enfant, "Anne").personne_id, de(&lea, "Anne").personne_id);
        assert_eq!(de(enfant, "Paul").personne_id, de(&lea, "Paul").personne_id);
        assert_eq!(de(enfant, "Anne").foyer_id, de(&lea, "Anne").foyer_id);
    }
    assert_eq!(compter(&ent, PERSONNES, etab).await, avant + 2);
}

/// CHOIX : sans e-mail, aucun rapprochement (une fiche et un foyer par enfant).
#[tokio::test]
async fn choix_fratrie_sans_email_fiches_distinctes() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    importer(
        &ent,
        &c,
        &format!(
            "Roux{s};Léa;01/04/2014;Roux;Anne;;mere;oui;;;;;\nRoux{s};Tom;01/04/2015;Roux;Anne;;mere;oui;;;;;\n"
        ),
    )
    .await;
    let nom = format!("Roux{s}");
    let lea = liens(&ent, etab, &nom, "Léa").await;
    let tom = liens(&ent, etab, &nom, "Tom").await;
    assert_ne!(lea[0].personne_id, tom[0].personne_id);
    assert_ne!(lea[0].foyer_id, tom[0].foyer_id);
}

/// DÉFAUT (mineur, aucun droit élargi) : la même mère, même e-mail, écrite avec puis sans
/// accent, donne deux fiches et deux foyers.
#[tokio::test]
async fn defaut_fratrie_parent_ecrit_sans_accent() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let avant = compter(&ent, PERSONNES, etab).await;
    importer(
        &ent,
        &c,
        &format!("Petit{s};Léa;01/04/2014;Petit;Hélène;h-{s}@exemple.test;mere;oui;;;;;\n"),
    )
    .await;
    importer(
        &ent,
        &c,
        &format!("Petit{s};Tom;01/04/2015;PETIT;HELENE;h-{s}@exemple.test;mere;oui;;;;;\n"),
    )
    .await;
    assert_eq!(compter(&ent, PERSONNES, etab).await, avant + 1);
}

#[tokio::test]
async fn meme_email_deux_parents_prenoms_differents() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let parents = format!(
        "Blanc;Anne;famille-{s}@exemple.test;mere;oui;Blanc;Paul;famille-{s}@exemple.test;pere;oui"
    );
    importer(
        &ent,
        &c,
        &format!("Blanc{s};Léa;01/04/2014;{parents}\nBlanc{s};Tom;01/04/2015;{parents}\n"),
    )
    .await;
    let nom = format!("Blanc{s}");
    let lea = liens(&ent, etab, &nom, "Léa").await;
    let tom = liens(&ent, etab, &nom, "Tom").await;
    assert_ne!(de(&lea, "Anne").personne_id, de(&lea, "Paul").personne_id);
    assert_eq!(de(&tom, "Anne").personne_id, de(&lea, "Anne").personne_id);
    assert_eq!(de(&tom, "Paul").personne_id, de(&lea, "Paul").personne_id);
}

/// DÉFAUT : sans prénom et avec un e-mail de famille, le second enfant choisit deux fois la
/// même fiche ; l'application de **tout le lot** échoue.
#[tokio::test]
async fn defaut_email_de_famille_sans_prenom_bloque_tout_le_lot() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let parents = format!("Faure;;f-{s}@exemple.test;mere;oui;Faure;;f-{s}@exemple.test;pere;oui");
    let lot = previsualiser(
        &ent,
        &c,
        &format!("{ENTETE}Faure{s};Léa;01/04/2014;{parents}\nFaure{s};Tom;01/04/2015;{parents}\n"),
        false,
    )
    .await;
    assert_eq!(lot.nb_a_creer, 2);
    let (a, ar) = adm(&c);
    let r = ent.appliquer_import_for_actor(etab, a, ar, lot.id).await;
    assert!(r.is_ok(), "lot entier bloqué : {:?}", r.err());
    let tom = liens(&ent, etab, &format!("Faure{s}"), "Tom").await;
    assert_eq!(tom.len(), 2);
}

#[tokio::test]
async fn parents_homonymes_de_deux_familles_jamais_confondus() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let avant = compter(&ent, PERSONNES, etab).await;
    importer(
        &ent,
        &c,
        &format!(
            "Aaa{s};Léa;01/04/2014;Martin;Marie;m1-{s}@exemple.test;mere;oui;;;;;\n\
Bbb{s};Tom;01/04/2015;Martin;Marie;m2-{s}@exemple.test;mere;oui;;;;;\n\
Ccc{s};Max;01/04/2015;Martin;Marie;;mere;oui;;;;;\n"
        ),
    )
    .await;
    assert_eq!(compter(&ent, PERSONNES, etab).await, avant + 3);
}

/// DÉFAUT : « repris sans aucun droit » ; en réalité les colonnes `peut_*` sont fausses mais
/// toutes les rubriques sans colonne (cahier, messagerie, documents…) restent ouvertes (6455).
#[tokio::test]
async fn defaut_contact_non_legal_aucun_droit() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    importer(
        &ent,
        &c,
        &format!("Noel{s};Léa;01/04/2014;Noel;Anne;a-{s}@exemple.test;mere;oui;Vidal;Josette;j-{s}@exemple.test;autre;non\n"),
    )
    .await;
    let l = liens(&ent, etab, &format!("Noel{s}"), "Léa").await;
    let grand_mere = de(&l, "Josette");
    assert!(aucun_droit(grand_mere), "{grand_mere:?}");
    assert_ne!(grand_mere.foyer_id, de(&l, "Anne").foyer_id);
    let ouvertes: Vec<String> = sqlx::query_scalar(
        "SELECT rubrique FROM ent_eleve_lien_rubrique WHERE etablissement_id = $1 AND id = $2 ORDER BY rubrique",
    )
    .bind(etab)
    .bind(grand_mere.lien_id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        ouvertes.is_empty(),
        "rubriques ouvertes au contact non légal : {ouvertes:?}"
    );
    // Saisi par erreur, il se retire : ces fermetures ne sont pas une décision de l'établissement.
    // Le retrait d'un lien passe par un compte rattaché : on en rattache un.
    // La colonne `user_id` du lien suit la fiche personne (déclencheur).
    let compte = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name) VALUES ($1, $2, '!', 'Contact fictif')")
        .bind(compte)
        .bind(format!("contact-{s}@exemple.test"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_personne SET user_id = $2 WHERE id = $1")
        .bind(grand_mere.personne_id)
        .bind(compte)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve_lien SET personne_id = personne_id WHERE id = $1")
        .bind(grand_mere.lien_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (d, dr) = dir(&c);
    ent.delete_lien_eleve_for_actor(dr, etab, None, grand_mere.lien_id, d)
        .await
        .expect("retrait du contact non légal");
}

#[tokio::test]
async fn un_seul_responsable_ou_aucun() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let lot = importer(
        &ent,
        &c,
        &format!(
            "Seul{s};Léa;01/04/2014;Seul;Anne;;mere;oui;;;;;\nSeul{s};Tom;01/04/2015;;;;;;;;;;\n"
        ),
    )
    .await;
    assert_eq!(lot.nb_creees, 2);
    let nom = format!("Seul{s}");
    let lea = liens(&ent, etab, &nom, "Léa").await;
    assert_eq!(lea.len(), 1);
    assert!(lea[0].est_payeur && lea[0].part_paiement == Some(100));
    assert!(liens(&ent, etab, &nom, "Tom").await.is_empty());
}

/// CHOIX : le format n'a ni adresse ni « séparés » ; deux responsables légaux sont toujours
/// mis dans le même foyer, et seul le premier paie.
#[tokio::test]
async fn choix_parents_separes_meme_foyer_et_un_seul_payeur() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    importer(
        &ent,
        &c,
        &format!("Sep{s};Léa;01/04/2014;Sep;Anne;a-{s}@exemple.test;mere;oui;Autre;Paul;p-{s}@exemple.test;pere;oui\n"),
    )
    .await;
    let l = liens(&ent, etab, &format!("Sep{s}"), "Léa").await;
    let (anne, paul) = (de(&l, "Anne"), de(&l, "Paul"));
    assert_eq!(anne.foyer_id, paul.foyer_id);
    assert!(anne.est_payeur && !paul.est_payeur);
    for p in [anne, paul] {
        assert!(
            p.autorite_parentale && p.peut_voir_notes && p.peut_voir_vs && p.peut_justifier_absence
        );
        assert!(!p.peut_autoriser_sorties);
    }
}

/// DÉFAUT : la mère reprise garde le foyer de l'ex ; son nouveau conjoint y est placé, et
/// partage donc le foyer (et l'adresse) de l'ex-conjoint.
#[tokio::test]
async fn defaut_famille_recomposee_nouveau_conjoint_dans_le_foyer_de_l_ex() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let anne = format!("Roy;Anne;a-{s}@exemple.test;mere;oui");
    importer(
        &ent,
        &c,
        &format!("Roy{s};Léa;01/04/2012;{anne};Roy;Paul;p-{s}@exemple.test;pere;oui\n"),
    )
    .await;
    importer(
        &ent,
        &c,
        &format!("Lang{s};Tom;01/04/2018;{anne};Lang;Marc;m-{s}@exemple.test;pere;oui\n"),
    )
    .await;
    let lea = liens(&ent, etab, &format!("Roy{s}"), "Léa").await;
    let tom = liens(&ent, etab, &format!("Lang{s}"), "Tom").await;
    assert_eq!(de(&tom, "Anne").personne_id, de(&lea, "Anne").personne_id);
    // Jamais de droit croisé entre les demi-fratries.
    assert_eq!((lea.len(), tom.len()), (2, 2));
    assert_ne!(de(&tom, "Marc").foyer_id, de(&lea, "Paul").foyer_id);
    // Troisième enfant : le nouveau couple reste dans son foyer, sans en créer un autre.
    importer(
        &ent,
        &c,
        &format!("Lang{s};Zoé;01/04/2020;{anne};Lang;Marc;m-{s}@exemple.test;pere;oui\n"),
    )
    .await;
    let zoe = liens(&ent, etab, &format!("Lang{s}"), "Zoé").await;
    assert_eq!(de(&zoe, "Anne").foyer_id, de(&tom, "Anne").foyer_id);
    assert_eq!(de(&zoe, "Marc").foyer_id, de(&tom, "Marc").foyer_id);
}

/// CHOIX : pour un enfant majeur, les parents reçoivent les mêmes cases que pour un mineur ;
/// l'import ne lie pas l'élève à lui-même.
#[tokio::test]
async fn choix_enfant_majeur() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    importer(
        &ent,
        &c,
        &format!("Maj{s};Léa;01/04/2000;Maj;Anne;a-{s}@exemple.test;mere;oui;;;;;\n"),
    )
    .await;
    let l = liens(&ent, etab, &format!("Maj{s}"), "Léa").await;
    assert_eq!(l.len(), 1);
    assert!(l[0].peut_voir_notes && l[0].peut_voir_vs && l[0].peut_justifier_absence);
}

/// Relancer un import ne réélargit pas des droits retirés et ne rouvre pas un lien fermé.
#[tokio::test]
async fn relance_ne_reelargit_ni_ne_rouvre() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let ligne = format!("Rel{s};Léa;01/04/2014;Rel;Anne;a-{s}@exemple.test;mere;oui;Rel;Paul;p-{s}@exemple.test;pere;oui\n");
    importer(&ent, &c, &ligne).await;
    let nom = format!("Rel{s}");
    let avant = liens(&ent, etab, &nom, "Léa").await;
    let (d, dr) = dir(&c);
    ent.suspendre_lien_for_actor(
        etab,
        d,
        dr,
        de(&avant, "Paul").lien_id,
        "Décision de justice",
        None,
    )
    .await
    .unwrap();
    let anne = de(&avant, "Anne");
    ent.modifier_lien_for_actor(
        etab,
        d,
        dr,
        anne.lien_id,
        &crate::dossier_personnes::LienSaisie {
            personne_id: Some(anne.personne_id),
            foyer_id: anne.foyer_id,
            lien: "mere".into(),
            autorite_parentale: true,
            garde: None,
            date_debut: None,
            date_fin: None,
            peut_voir_notes: false,
            peut_voir_vs: false,
            peut_justifier_absence: false,
            peut_autoriser_sorties: false,
        },
    )
    .await
    .unwrap();
    let retires = liens(&ent, etab, &nom, "Léa").await;
    let (eleves, personnes, nb_liens) = (
        compter(&ent, ELEVES, etab).await,
        compter(&ent, PERSONNES, etab).await,
        compter(&ent, LIENS, etab).await,
    );
    // Même fichier, puis le même sans colonnes « légal » en les déclarant tous légaux.
    let relance = importer(&ent, &c, &ligne).await;
    assert_eq!((relance.nb_existantes, relance.nb_creees), (1, 0));
    let sans_colonne = format!(
        "nom;prenom;date_naissance;resp1_nom;resp1_prenom;resp1_email\n{nom};Léa;01/04/2014;Rel;Paul;p-{s}@exemple.test\n"
    );
    let lot = previsualiser(&ent, &c, &sans_colonne, true).await;
    let (a, ar) = adm(&c);
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    assert_eq!(liens(&ent, etab, &nom, "Léa").await, retires);
    assert!(de(&retires, "Paul").suspendu);
    assert_eq!(compter(&ent, ELEVES, etab).await, eleves);
    assert_eq!(compter(&ent, PERSONNES, etab).await, personnes);
    assert_eq!(compter(&ent, LIENS, etab).await, nb_liens);
}

/// CHOIX : la suspension vaut pour un enfant ; un cadet importé ensuite donne au même parent
/// un lien actif avec tous les droits, sans avertissement.
#[tokio::test]
async fn choix_lien_suspendu_puis_cadet_importe() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let paul = format!("Sus;Paul;p-{s}@exemple.test;pere;oui;;;;;");
    importer(&ent, &c, &format!("Sus{s};Léa;01/04/2014;{paul}\n")).await;
    let nom = format!("Sus{s}");
    let lea = liens(&ent, etab, &nom, "Léa").await;
    let (d, dr) = dir(&c);
    ent.suspendre_lien_for_actor(etab, d, dr, lea[0].lien_id, "Décision de justice", None)
        .await
        .unwrap();
    importer(&ent, &c, &format!("Sus{s};Tom;01/04/2016;{paul}\n")).await;
    let tom = liens(&ent, etab, &nom, "Tom").await;
    assert_eq!(tom[0].personne_id, lea[0].personne_id);
    assert!(!tom[0].suspendu && tom[0].peut_voir_notes);
    assert!(liens(&ent, etab, &nom, "Léa").await[0].suspendu);
}

/// DÉFAUT : le même enfant réécrit sans accent devient une seconde fiche, avec un lien actif
/// pour le parent dont le lien avait été fermé.
#[tokio::test]
async fn defaut_relance_sans_accent_duplique_l_enfant_et_rouvre_le_lien() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let paul = format!("Dup;Paul;p-{s}@exemple.test;pere;oui;;;;;");
    importer(&ent, &c, &format!("Dup{s};Zoé;01/04/2014;{paul}\n")).await;
    let l = liens(&ent, etab, &format!("Dup{s}"), "Zoé").await;
    let (d, dr) = dir(&c);
    ent.suspendre_lien_for_actor(etab, d, dr, l[0].lien_id, "Décision de justice", None)
        .await
        .unwrap();
    let eleves = compter(&ent, ELEVES, etab).await;
    let relance = importer(&ent, &c, &format!("Dup{s};Zoe;01/04/2014;{paul}\n")).await;
    assert_eq!(relance.nb_creees, 0, "{:?}", relance.lignes);
    assert_eq!(compter(&ent, ELEVES, etab).await, eleves);
}

/// DÉFAUT : même INE, même enfant, majuscules accentuées (usage SIECLE) : rejet « INE déjà
/// attribué à un autre élève » (`eq_ignore_ascii_case`).
#[tokio::test]
async fn defaut_meme_ine_majuscules_accentuees() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let s = suffixe();
    let csv = format!("nom;prenom;date_naissance;ine\nLefèvre{s};Éloïse;01/04/2014;123456789AB\n");
    let lot = previsualiser(&ent, &c, &csv, false).await;
    let (a, ar) = adm(&c);
    ent.appliquer_import_for_actor(c.etablissement_id, a, ar, lot.id)
        .await
        .unwrap();
    let lot = previsualiser(
        &ent,
        &c,
        &csv.replace(
            &format!("Lefèvre{s};Éloïse"),
            &format!("Lefèvre{s};Éloïse").to_uppercase(),
        ),
        false,
    )
    .await;
    assert_eq!(
        (lot.nb_existantes, lot.nb_rejets),
        (1, 0),
        "{:?}",
        lot.lignes
    );
}

/// SIECLE de bout en bout : contact non légal sans droit dans le lien, fratrie partagée,
/// relance sans effet.
#[tokio::test]
async fn siecle_fratrie_contact_non_legal_et_relance() {
    let Some((ent, c)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = c.etablissement_id;
    let s = suffixe();
    let eleves = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><BEE_ELEVES><ELEVES>
<ELEVE ELEVE_ID="1"><NOM_DE_FAMILLE>Sie{s}</NOM_DE_FAMILLE><PRENOM>Léa</PRENOM><DATE_NAISS>03/04/2014</DATE_NAISS></ELEVE>
<ELEVE ELEVE_ID="2"><NOM_DE_FAMILLE>Sie{s}</NOM_DE_FAMILLE><PRENOM>Tom</PRENOM><DATE_NAISS>03/04/2015</DATE_NAISS></ELEVE>
</ELEVES></BEE_ELEVES>"#
    );
    let lien = |e: u8, p: &str, legal: u8| {
        format!("<RESPONSABLE_ELEVE><ELEVE_ID>{e}</ELEVE_ID><PERSONNE_ID>{p}</PERSONNE_ID><RESP_LEGAL>{legal}</RESP_LEGAL></RESPONSABLE_ELEVE>")
    };
    let responsables = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><BEE_RESPONSABLES><PERSONNES>
<PERSONNE PERSONNE_ID="P1"><NOM_USAGE>Sie</NOM_USAGE><PRENOM>Anne</PRENOM><MEL>a-{s}@exemple.test</MEL></PERSONNE>
<PERSONNE PERSONNE_ID="P2"><NOM_USAGE>Vidal</NOM_USAGE><PRENOM>Josette</PRENOM><MEL>a-{s}@exemple.test</MEL></PERSONNE>
</PERSONNES><RESPONSABLES>{}{}{}{}</RESPONSABLES></BEE_RESPONSABLES>"#,
        lien(1, "P1", 1),
        lien(1, "P2", 0),
        lien(2, "P1", 1),
        lien(2, "P2", 0),
    );
    let lecture = ent_echanges::siecle::lire(&ent_echanges::siecle::FichiersSiecle {
        eleves: &eleves,
        responsables: Some(&responsables),
    })
    .unwrap();
    let csv = ent_echanges::siecle::vers_csv_scolia(&lecture.eleves);
    let (a, ar) = adm(&c);
    let lot = previsualiser(&ent, &c, &csv, false).await;
    ent.appliquer_import_for_actor(etab, a, ar, lot.id)
        .await
        .unwrap();
    let nom = format!("Sie{s}");
    let lea = liens(&ent, etab, &nom, "Léa").await;
    let tom = liens(&ent, etab, &nom, "Tom").await;
    for enfant in [&lea, &tom] {
        assert!(aucun_droit(de(enfant, "Josette")));
        assert!(de(enfant, "Anne").autorite_parentale);
    }
    assert_eq!(de(&lea, "Anne").personne_id, de(&tom, "Anne").personne_id);
    assert_eq!(
        de(&lea, "Josette").personne_id,
        de(&tom, "Josette").personne_id
    );
    let relance = previsualiser(&ent, &c, &csv, false).await;
    assert_eq!((relance.nb_existantes, relance.nb_a_creer), (2, 0));
}
