//! Épreuves de la **reprise** des imports d'élèves (`scolia_eleves_v1` et SIECLE), données fictives,
//! base locale de test (feature `labo`) ; sans `ENT_DATABASE_URL`, les scénarios sont ignorés.
//!
//! Les tests `defaut_*` décrivent le comportement attendu et échouent tant que le défaut est là.
//! Les tests `choix_*` figent un comportement actuel qui relève d'un choix produit.

use super::tests_inscriptions::{adm, compter, labo};
use super::*;
use crate::scolarite::{ClotureScolarisation, OuvertureScolarisation};
use domain_eleve::{CreateEleve, EtablissementScolarite, MotifEntree, MotifSortie};
use ent_types::inscriptions::{ImportBody, LotImportDto, TraiterLigneBody};
use std::time::Duration;
use uuid::Uuid;

const ENTETE: &str = "nom;prenom;date_naissance;sexe;ine;classe;resp1_nom;resp1_prenom;resp1_email;resp1_lien;resp1_legal;resp2_nom;resp2_prenom;resp2_email;resp2_lien;resp2_legal\n";

const ELEVES: &str = "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1";

fn suffixe() -> String {
    Uuid::new_v4().simple().to_string()[..6].to_string()
}

fn ine() -> String {
    format!("IN{}", &Uuid::new_v4().simple().to_string()[..9].to_uppercase())
}

/// Ligne CSV sans responsable.
fn ligne(nom: &str, prenom: &str, ine: &str, classe: &str) -> String {
    format!("{nom};{prenom};02/05/2014;F;{ine};{classe};;;;;;;;;;\n")
}

/// Classe de l'année courante (créée au besoin, avec l'année).
async fn classe(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    let annee: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    let annee = match annee {
        Some((a,)) => a,
        None => {
            let a = Uuid::new_v4();
            let today = domain_eleve::horloge::jour_paris();
            sqlx::query(
                "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
                 VALUES ($1,$2,$3,$4,$5,true)",
            )
            .bind(a)
            .bind(etab)
            .bind(format!("courante-{}", &a.simple().to_string()[..6]))
            .bind(today - chrono::Duration::days(60))
            .bind(today + chrono::Duration::days(240))
            .execute(ent.pool_verif())
            .await
            .unwrap();
            a
        }
    };
    let c: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = $3",
    )
    .bind(etab)
    .bind(annee)
    .bind(code)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    if let Some((c,)) = c {
        return c;
    }
    let c = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,$4)")
        .bind(c)
        .bind(etab)
        .bind(annee)
        .bind(code)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    c
}

async fn apercu(ent: &PgEnt, c: &LaboCast, lignes: &str) -> LotImportDto {
    let (a, ar) = adm(c);
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "reprise.csv".into(),
        contenu: format!("{ENTETE}{lignes}"),
    };
    ent.previsualiser_import_for_actor(c.etablissement_id, a, ar, &body)
        .await
        .unwrap()
}

async fn appliquer(ent: &PgEnt, c: &LaboCast, lot: Uuid) -> LotImportDto {
    let (a, ar) = adm(c);
    ent.appliquer_import_for_actor(c.etablissement_id, a, ar, lot)
        .await
        .unwrap()
}

async fn importer(ent: &PgEnt, c: &LaboCast, lignes: &str) -> LotImportDto {
    let lot = apercu(ent, c, lignes).await;
    appliquer(ent, c, lot.id).await
}

/// (élèves, personnes, foyers, liens, affectations) de l'établissement.
async fn effectifs(ent: &PgEnt, etab: Uuid) -> [i64; 5] {
    let mut out = [0; 5];
    for (i, table) in [
        "ent_eleve",
        "ent_personne",
        "ent_foyer",
        "ent_eleve_lien",
        "ent_affectation",
    ]
    .iter()
    .enumerate()
    {
        out[i] = compter(
            ent,
            &format!("SELECT count(*) FROM {table} WHERE etablissement_id = $1"),
            etab,
        )
        .await;
    }
    out
}

async fn classes_ouvertes(ent: &PgEnt, eleve: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT classe_id FROM ent_affectation WHERE eleve_id = $1 AND classe_id IS NOT NULL AND date_fin IS NULL",
    )
    .bind(eleve)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

async fn saisir(ent: &PgEnt, etab: Uuid, nom: &str, prenom: &str, naissance: Option<chrono::NaiveDate>) -> Uuid {
    ent.create_eleve(CreateEleve {
        etablissement_id: etab,
        nom: nom.into(),
        prenom: prenom.into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: naissance,
        numero_badge: None,
        redoublant: false,
        classe: None,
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

#[tokio::test]
async fn meme_import_relance_aucun_doublon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    classe(&ent, etab, "6R").await;
    let s = suffixe();
    let ine = ine();
    let parents = format!(
        "Fictif{s};Anne;anne-{s}@exemple.test;mere;oui;Fictif{s};Paul;paul-{s}@exemple.test;pere;oui"
    );
    let lignes = format!(
        "Fictif{s};Lou;02/05/2014;F;{ine};6R;{parents}\nFictif{s};Max;03/06/2012;M;;6R;{parents}\n"
    );
    assert_eq!(importer(&ent, &c, &lignes).await.nb_creees, 2);
    let avant = effectifs(&ent, etab).await;
    let lot = importer(&ent, &c, &lignes).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes, lot.nb_rejets), (0, 2, 0));
    assert_eq!(effectifs(&ent, etab).await, avant);
}

#[tokio::test]
async fn siecle_relance_aucun_doublon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    classe(&ent, etab, "6R").await;
    let s = suffixe();
    let ine = ine();
    let eleves = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><BEE_ELEVES><DONNEES><ELEVES>
<ELEVE ELEVE_ID="1"><ID_NATIONAL>{ine}</ID_NATIONAL><NOM_DE_FAMILLE>SIECLE{s}</NOM_DE_FAMILLE><PRENOM>Nina</PRENOM><DATE_NAISS>02/05/2014</DATE_NAISS><CODE_SEXE>2</CODE_SEXE></ELEVE>
</ELEVES><STRUCTURES><STRUCTURES_ELEVE ELEVE_ID="1"><STRUCTURE><CODE_STRUCTURE>6R</CODE_STRUCTURE><TYPE_STRUCTURE>D</TYPE_STRUCTURE></STRUCTURE></STRUCTURES_ELEVE></STRUCTURES></DONNEES></BEE_ELEVES>"#
    );
    let resp = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><BEE_RESPONSABLES><DONNEES><PERSONNES>
<PERSONNE PERSONNE_ID="P1"><NOM_USAGE>SIECLE{s}</NOM_USAGE><PRENOM>Eva</PRENOM><MEL>eva-{s}@exemple.test</MEL></PERSONNE>
</PERSONNES><RESPONSABLES><RESPONSABLE_ELEVE><ELEVE_ID>1</ELEVE_ID><PERSONNE_ID>P1</PERSONNE_ID><RESP_LEGAL>1</RESP_LEGAL><CODE_PARENTE>20</CODE_PARENTE></RESPONSABLE_ELEVE></RESPONSABLES></DONNEES></BEE_RESPONSABLES>"#
    );
    let lecture = ent_echanges::siecle::lire(&ent_echanges::siecle::FichiersSiecle {
        eleves: &eleves,
        responsables: Some(&resp),
    })
    .unwrap();
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "SIECLE".into(),
        contenu: ent_echanges::siecle::vers_csv_scolia(&lecture.eleves),
    };
    let (a, ar) = adm(&c);
    let lot = ent.previsualiser_import_for_actor(etab, a, ar, &body).await.unwrap();
    assert_eq!(appliquer(&ent, &c, lot.id).await.nb_creees, 1);
    let avant = effectifs(&ent, etab).await;
    let lot = ent.previsualiser_import_for_actor(etab, a, ar, &body).await.unwrap();
    let lot = appliquer(&ent, &c, lot.id).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(effectifs(&ent, etab).await, avant);
}

#[tokio::test]
async fn fichier_corrige_prenom_change_avec_ine_est_rejete_sans_doublon() {
    let Some((ent, c)) = labo().await else { return };
    let s = suffixe();
    let ine = ine();
    importer(&ent, &c, &ligne(&format!("Corrige{s}"), "Lou", &ine, "")).await;
    let avant = compter(&ent, ELEVES, c.etablissement_id).await;
    let lot = importer(&ent, &c, &ligne(&format!("Corrige{s}"), "Louise", &ine, "")).await;
    assert_eq!((lot.nb_creees, lot.nb_rejets), (0, 1));
    assert_eq!(compter(&ent, ELEVES, c.etablissement_id).await, avant);
}

/// Sans INE (et l'identifiant SIECLE n'est pas conservé), un prénom corrigé crée une seconde fiche.
#[tokio::test]
async fn choix_prenom_corrige_sans_ine_cree_une_seconde_fiche() {
    let Some((ent, c)) = labo().await else { return };
    let s = suffixe();
    importer(&ent, &c, &ligne(&format!("SansIne{s}"), "Lou", "", "")).await;
    let lot = importer(&ent, &c, &ligne(&format!("SansIne{s}"), "Louise", "", "")).await;
    assert_eq!(lot.nb_creees, 1);
}

/// Changement de classe ou INE ajouté dans le fichier : l'élève présent n'est pas modifié.
#[tokio::test]
async fn choix_changement_de_classe_et_ine_ajoute_ignores() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let r = classe(&ent, etab, "6R").await;
    classe(&ent, etab, "6S").await;
    let nom = format!("Classe{}", suffixe());
    let lot = importer(&ent, &c, &ligne(&nom, "Lou", "", "6R")).await;
    let eleve = lot.lignes[0].eleve_id.unwrap();
    let lot = importer(&ent, &c, &ligne(&nom, "Lou", &ine(), "6S")).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(classes_ouvertes(&ent, eleve).await, vec![r]);
    let sans_ine: bool = sqlx::query_scalar("SELECT ine IS NULL FROM ent_eleve WHERE id = $1")
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(sans_ine);
}

/// Élève parti puis revenu : le réimport ne crée pas de doublon, et ne rouvre rien de lui-même.
#[tokio::test]
async fn eleve_parti_puis_revenu_aucun_doublon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let acteur = adm(&c).0;
    classe(&ent, etab, "6R").await;
    let lignes = ligne(&format!("Parti{}", suffixe()), "Lou", &ine(), "6R");
    let lot = importer(&ent, &c, &lignes).await;
    let eleve = lot.lignes[0].eleve_id.unwrap();
    let jour = domain_eleve::horloge::jour_paris();
    ent.cloturer_scolarisation_systeme(ClotureScolarisation {
        etablissement_id: etab,
        eleve_id: eleve,
        date_sortie: jour,
        motif: MotifSortie::Demenagement,
        motif_libre: None,
        destination: EtablissementScolarite::default(),
        exeat_document_id: None,
        acteur: Some(acteur),
    })
    .await
    .unwrap();
    let ouvertes = "SELECT count(*) FROM ent_eleve_scolarisation WHERE eleve_id = $1 AND date_sortie IS NULL";
    let avant = compter(&ent, ELEVES, etab).await;
    let lot = importer(&ent, &c, &lignes).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(compter(&ent, ELEVES, etab).await, avant);
    assert_eq!(compter(&ent, ouvertes, eleve).await, 0, "la sortie n'est pas défaite par l'import");
    assert!(classes_ouvertes(&ent, eleve).await.is_empty());
    ent.reintegrer_eleve_systeme(OuvertureScolarisation {
        etablissement_id: etab,
        eleve_id: eleve,
        date_entree: jour,
        motif: MotifEntree::Retour,
        origine: EtablissementScolarite::default(),
        source: "saisie".into(),
        source_ref: None,
        acteur: Some(acteur),
    })
    .await
    .unwrap();
    let lot = importer(&ent, &c, &lignes).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(compter(&ent, ELEVES, etab).await, avant);
    assert_eq!(compter(&ent, ouvertes, eleve).await, 1);
    assert!(classes_ouvertes(&ent, eleve).await.len() <= 1);
}

#[tokio::test]
async fn jumeaux_crees_une_seule_fois() {
    let Some((ent, c)) = labo().await else { return };
    let nom = format!("Jumeau{}", suffixe());
    let lignes = format!("{}{}", ligne(&nom, "Lou", "", ""), ligne(&nom, "Zoé", "", ""));
    assert_eq!(importer(&ent, &c, &lignes).await.nb_creees, 2);
    assert_eq!(importer(&ent, &c, &lignes).await.nb_existantes, 2);
}

#[tokio::test]
async fn eleve_saisi_a_la_main_reconnu() {
    let Some((ent, c)) = labo().await else { return };
    let s = suffixe();
    let naissance = chrono::NaiveDate::from_ymd_opt(2014, 5, 2);
    let id = saisir(&ent, c.etablissement_id, &format!("Lefèvre{s}"), "Élodie", naissance).await;
    let majuscules = format!("LEFÈVRE{}", s.to_uppercase());
    let lot = importer(&ent, &c, &ligne(&majuscules, "ÉLODIE", "", "")).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(lot.lignes[0].eleve_id, Some(id));
}

/// Fiche saisie sans date de naissance : l'import en crée une seconde, sans avertissement.
#[tokio::test]
async fn choix_saisie_sans_date_de_naissance_non_rapprochee() {
    let Some((ent, c)) = labo().await else { return };
    let nom = format!("SansDate{}", suffixe());
    saisir(&ent, c.etablissement_id, &nom, "Lou", None).await;
    let lot = importer(&ent, &c, &ligne(&nom, "Lou", "", "")).await;
    assert_eq!(lot.nb_creees, 1);
}

#[tokio::test]
async fn apercu_perime_reverifie_a_l_application() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let nom = format!("Perime{}", suffixe());
    let lot = apercu(&ent, &c, &ligne(&nom, "Lou", "", "")).await;
    assert_eq!(lot.nb_a_creer, 1);
    let naissance = chrono::NaiveDate::from_ymd_opt(2014, 5, 2);
    let id = saisir(&ent, etab, &nom, "Lou", naissance).await;
    let avant = compter(&ent, ELEVES, etab).await;
    let lot = appliquer(&ent, &c, lot.id).await;
    assert_eq!((lot.nb_creees, lot.nb_existantes), (0, 1));
    assert_eq!(lot.lignes[0].eleve_id, Some(id));
    assert_eq!(compter(&ent, ELEVES, etab).await, avant);
}

#[tokio::test]
async fn double_validation_du_meme_lot() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let lot = apercu(&ent, &c, &ligne(&format!("Double{}", suffixe()), "Lou", "", "")).await;
    let avant = compter(&ent, ELEVES, etab).await;
    let (x, y) = tokio::join!(
        ent.appliquer_import_for_actor(etab, a, ar, lot.id),
        ent.appliquer_import_for_actor(etab, a, ar, lot.id),
    );
    assert!(x.is_ok() != y.is_ok(), "une seule des deux validations passe");
    assert_eq!(compter(&ent, ELEVES, etab).await, avant + 1);
}

/// Deux lots du même fichier (deux aperçus) validés en même temps.
#[tokio::test]
async fn defaut_validations_simultanees_de_deux_lots_sans_doublon() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let nom = format!("Simul{}", suffixe());
    let lignes: String = (0..20)
        .map(|i| ligne(&nom, &format!("Prenom{i}"), &ine(), ""))
        .collect();
    let un = apercu(&ent, &c, &lignes).await;
    let deux = apercu(&ent, &c, &lignes).await;
    let avant = compter(&ent, ELEVES, etab).await;
    let (x, y) = tokio::join!(
        ent.appliquer_import_for_actor(etab, a, ar, un.id),
        ent.appliquer_import_for_actor(etab, a, ar, deux.id),
    );
    assert!(x.is_ok() || y.is_ok());
    assert_eq!(compter(&ent, ELEVES, etab).await, avant + 20, "élèves en double");
}

/// Pendant qu'une application tient le lot, le traitement d'un rejet doit attendre.
#[tokio::test]
async fn defaut_traiter_un_rejet_attend_la_fin_de_l_application() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let lot = apercu(&ent, &c, &ligne(&format!("Attente{}", suffixe()), "Lou", "", "ZZ")).await;
    assert_eq!(lot.nb_rejets, 1);
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT id FROM ent_import_lot WHERE id = $1 FOR UPDATE")
        .bind(lot.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let body = TraiterLigneBody {
        action: "ignorer".into(),
        ..Default::default()
    };
    let r = tokio::time::timeout(
        Duration::from_secs(2),
        ent.traiter_ligne_import_for_actor(etab, a, ar, lot.lignes[0].id, &body),
    )
    .await;
    assert!(r.is_err(), "le rejet a été traité pendant que le lot était verrouillé");
    tx.rollback().await.unwrap();
}

/// Deux élèves homonymes, nés le même jour, avec deux INE : aucun ne doit être absorbé en silence.
#[tokio::test]
async fn defaut_homonymes_a_ine_differents_dans_le_meme_fichier() {
    let Some((ent, c)) = labo().await else { return };
    let nom = format!("Homo{}", suffixe());
    let lignes = format!("{}{}", ligne(&nom, "Lou", &ine(), ""), ligne(&nom, "Lou", &ine(), ""));
    let lot = importer(&ent, &c, &lignes).await;
    assert_eq!(lot.nb_existantes, 0, "{:?}", lot.lignes);
}

#[tokio::test]
async fn defaut_homonyme_a_ine_different_d_un_eleve_present() {
    let Some((ent, c)) = labo().await else { return };
    let nom = format!("HomoBase{}", suffixe());
    importer(&ent, &c, &ligne(&nom, "Lou", &ine(), "")).await;
    let lot = apercu(&ent, &c, &ligne(&nom, "Lou", &ine(), "")).await;
    assert_eq!(lot.nb_existantes, 0, "{:?}", lot.lignes);
}

/// Même INE, casse différente sur des lettres accentuées (SIECLE écrit les noms en capitales).
#[tokio::test]
async fn defaut_meme_ine_capitales_accentuees_reconnu() {
    let Some((ent, c)) = labo().await else { return };
    let s = suffixe();
    let ine = ine();
    importer(&ent, &c, &ligne(&format!("Lefèvre{s}"), "Élodie", &ine, "")).await;
    let majuscules = format!("LEFÈVRE{}", s.to_uppercase());
    let lot = apercu(&ent, &c, &ligne(&majuscules, "ÉLODIE", &ine, "")).await;
    assert_eq!((lot.nb_existantes, lot.nb_rejets), (1, 0), "{:?}", lot.lignes);
}

/// Année sur deux chiffres (fichier rouvert dans un tableur) : rejet, pas un élève né en l'an 14.
#[test]
fn defaut_annee_sur_deux_chiffres_rejetee() {
    let mut m = std::collections::BTreeMap::new();
    m.insert("nom".to_string(), "Fictif".to_string());
    m.insert("prenom".to_string(), "Lou".to_string());
    m.insert("date_naissance".to_string(), "02/05/14".to_string());
    let (l, motifs) = crate::imports::valider_ligne(&m);
    assert!(!motifs.is_empty(), "date acceptée : {:?}", l.date_naissance);
}

/// Le même parent saisi deux fois sur la ligne du second enfant ne doit pas bloquer tout le lot.
#[tokio::test]
async fn defaut_parent_repete_ne_bloque_pas_le_lot() {
    let Some((ent, c)) = labo().await else { return };
    let (a, ar) = adm(&c);
    let s = suffixe();
    let p = format!("Repete{s};Anne;anne-{s}@exemple.test;mere;oui");
    importer(&ent, &c, &format!("Repete{s};Lou;02/05/2014;F;;;{p};;;;;\n")).await;
    let lot = apercu(&ent, &c, &format!("Repete{s};Max;03/06/2012;M;;;{p};{p}\n")).await;
    let r = ent
        .appliquer_import_for_actor(c.etablissement_id, a, ar, lot.id)
        .await;
    assert!(r.is_ok(), "{:?}", r.err());
}
