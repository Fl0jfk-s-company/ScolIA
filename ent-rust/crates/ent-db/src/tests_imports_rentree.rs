//! Réimport de rentrée : un élève déjà présent passe dans la classe du fichier, après aperçu,
//! sans toucher au passé (données fictives, base locale de test, feature `labo`).

use super::tests_inscriptions::{adm, labo};
use super::*;
use crate::scolarite::ChangementClasse;
use ent_types::inscriptions::{ImportBody, LigneImportDto, LotImportDto, TraiterLigneBody};
use uuid::Uuid;

const ENTETE: &str = "nom;prenom;date_naissance;sexe;ine;classe\n";

/// Année courante commencée il y a 60 jours, avec les classes demandées.
async fn classes(ent: &PgEnt, etab: Uuid, codes: &[&str]) -> Vec<Uuid> {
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
            let jour = domain_eleve::horloge::jour_paris();
            sqlx::query(
                "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
                 VALUES ($1,$2,$3,$4,$5,true)",
            )
            .bind(a)
            .bind(etab)
            .bind(format!("rentree-{}", &a.simple().to_string()[..6]))
            .bind(jour - chrono::Duration::days(60))
            .bind(jour + chrono::Duration::days(240))
            .execute(ent.pool_verif())
            .await
            .unwrap();
            a
        }
    };
    let mut ids = Vec::new();
    for code in codes {
        let existante: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND code = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(code)
        .fetch_optional(ent.pool_verif())
        .await
        .unwrap();
        let id = match existante {
            Some((i,)) => i,
            None => {
                let i = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,$4)")
                    .bind(i)
                    .bind(etab)
                    .bind(annee)
                    .bind(code)
                    .execute(ent.pool_verif())
                    .await
                    .unwrap();
                i
            }
        };
        ids.push(id);
    }
    ids
}

async fn apercu(ent: &PgEnt, c: &LaboCast, nom: &str, classe: &str) -> LotImportDto {
    let (a, ar) = adm(c);
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "rentree.csv".into(),
        contenu: format!("{ENTETE}{nom};Lou;02/05/2014;F;;{classe}\n"),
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

async fn choisir(
    ent: &PgEnt,
    c: &LaboCast,
    ligne: Uuid,
    action: &str,
    classe: Option<&str>,
) -> Result<LigneImportDto, EntDbError> {
    let (a, ar) = adm(c);
    let b = TraiterLigneBody {
        action: action.into(),
        corrections: classe
            .map(|x| ("classe".to_string(), x.to_string()))
            .into_iter()
            .collect(),
    };
    ent.traiter_ligne_import_for_actor(c.etablissement_id, a, ar, ligne, &b)
        .await
}

/// (classe, début, fin, origine) de toutes les affectations de classe de l'élève.
type Affectation = (Uuid, chrono::NaiveDate, Option<chrono::NaiveDate>, String);

async fn affectations(ent: &PgEnt, eleve: Uuid) -> Vec<Affectation> {
    sqlx::query_as(
        "SELECT classe_id, date_debut, date_fin, source FROM ent_affectation
          WHERE eleve_id = $1 AND classe_id IS NOT NULL ORDER BY date_debut",
    )
    .bind(eleve)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

fn ouverte(a: &[Affectation]) -> Uuid {
    a.iter().find(|x| x.2.is_none()).expect("une classe").0
}

/// Élève importé en 6R il y a 60 jours (affectation et période reculées d'autant).
async fn eleve_ancien(ent: &PgEnt, c: &LaboCast, nom: &str) -> Uuid {
    let lot = apercu(ent, c, nom, "6R").await;
    let eleve = appliquer(ent, c, lot.id).await.lignes[0].eleve_id.unwrap();
    let debut = domain_eleve::horloge::jour_paris() - chrono::Duration::days(60);
    for sql in [
        "UPDATE ent_affectation SET date_debut = $2 WHERE eleve_id = $1",
        "UPDATE ent_eleve_periode SET date_debut = $2 WHERE eleve_id = $1 AND kind = 'classe'",
    ] {
        sqlx::query(sql)
            .bind(eleve)
            .bind(debut)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    eleve
}

fn nom() -> String {
    format!("Rentree{}", &Uuid::new_v4().simple().to_string()[..6])
}

#[tokio::test]
async fn nouvelle_classe_vue_puis_appliquee_sans_toucher_au_passe_et_rejouable() {
    let Some((ent, c)) = labo().await else { return };
    let ids = classes(&ent, c.etablissement_id, &["6R", "6S"]).await;
    let nom = nom();
    let eleve = eleve_ancien(&ent, &c, &nom).await;
    let avant = affectations(&ent, eleve).await;

    let lot = apercu(&ent, &c, &nom, "6S").await;
    assert_eq!(
        (lot.nb_a_creer, lot.nb_existantes, lot.nb_changements_classe),
        (0, 1, 1)
    );
    let ch = lot.lignes[0].changement_classe.clone().unwrap();
    assert_eq!((ch.avant.as_deref(), ch.apres.as_str()), (Some("6R"), "6S"));
    assert_eq!((ch.a_la_main, ch.decision.as_str()), (false, "appliquer"));
    assert_eq!(
        affectations(&ent, eleve).await,
        avant,
        "l'aperçu n'écrit rien"
    );

    let fait = appliquer(&ent, &c, lot.id).await;
    assert_eq!(
        fait.lignes[0].changement_classe.as_ref().unwrap().decision,
        "changee"
    );
    let apres = affectations(&ent, eleve).await;
    let jour = domain_eleve::horloge::jour_paris();
    assert_eq!(apres.len(), 2);
    assert_eq!(
        (apres[0].0, apres[0].1, apres[0].2),
        (ids[0], avant[0].1, Some(jour - chrono::Duration::days(1)))
    );
    assert_eq!(
        (apres[1].0, apres[1].1, apres[1].2, apres[1].3.as_str()),
        (ids[1], jour, None, "lot")
    );
    let code: Option<String> = sqlx::query_scalar("SELECT classe FROM ent_eleve WHERE id = $1")
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(code.as_deref(), Some("6S"));

    let rejoue = apercu(&ent, &c, &nom, "6S").await;
    assert_eq!((rejoue.nb_a_creer, rejoue.nb_changements_classe), (0, 0));
    assert!(rejoue.lignes[0].changement_classe.is_none());
    appliquer(&ent, &c, rejoue.id).await;
    assert_eq!(affectations(&ent, eleve).await, apres);
}

#[tokio::test]
async fn classe_posee_a_la_main_gardee_sauf_demande_et_corrigeable() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ids = classes(&ent, etab, &["6R", "6S", "6T", "6U"]).await;
    let nom = nom();
    let eleve = eleve_ancien(&ent, &c, &nom).await;
    let (acteur, role) = adm(&c);
    ent.changer_classe(
        role,
        ChangementClasse {
            etablissement_id: etab,
            eleve_id: eleve,
            classe_id: ids[2],
            date_effet: domain_eleve::horloge::jour_paris(),
            acteur,
        },
    )
    .await
    .unwrap();

    let lot = apercu(&ent, &c, &nom, "6S").await;
    let ch = lot.lignes[0].changement_classe.clone().unwrap();
    assert_eq!((ch.a_la_main, ch.decision.as_str()), (true, "garder"));
    assert_eq!(lot.nb_changements_classe, 0);
    let ligne = lot.lignes[0].id;
    appliquer(&ent, &c, lot.id).await;
    assert_eq!(ouverte(&affectations(&ent, eleve).await), ids[2]);
    assert!(
        choisir(&ent, &c, ligne, "classe_appliquer", None)
            .await
            .is_err(),
        "lot déjà validé"
    );

    let lot = apercu(&ent, &c, &nom, "6S").await;
    let ligne = lot.lignes[0].id;
    assert!(choisir(&ent, &c, ligne, "classe_appliquer", Some("9Z"))
        .await
        .is_err());
    let l = choisir(&ent, &c, ligne, "classe_appliquer", Some("6u"))
        .await
        .unwrap();
    let ch = l.changement_classe.unwrap();
    assert_eq!(
        (ch.apres.as_str(), ch.decision.as_str()),
        ("6U", "appliquer")
    );
    let l = choisir(&ent, &c, ligne, "classe_garder", None)
        .await
        .unwrap();
    assert_eq!(l.changement_classe.unwrap().decision, "garder");
    choisir(&ent, &c, ligne, "classe_appliquer", None)
        .await
        .unwrap();
    appliquer(&ent, &c, lot.id).await;
    assert_eq!(ouverte(&affectations(&ent, eleve).await), ids[3]);
}

#[tokio::test]
async fn classe_changee_entre_apercu_et_validation_rien_ecrase() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ids = classes(&ent, etab, &["6R", "6S", "6T"]).await;
    let nom = nom();
    let eleve = eleve_ancien(&ent, &c, &nom).await;
    let lot = apercu(&ent, &c, &nom, "6S").await;
    let (acteur, role) = adm(&c);
    ent.changer_classe(
        role,
        ChangementClasse {
            etablissement_id: etab,
            eleve_id: eleve,
            classe_id: ids[2],
            date_effet: domain_eleve::horloge::jour_paris(),
            acteur,
        },
    )
    .await
    .unwrap();
    let fait = appliquer(&ent, &c, lot.id).await;
    assert_eq!(
        fait.lignes[0].changement_classe.as_ref().unwrap().decision,
        "impossible"
    );
    assert!(!fait.lignes[0].motifs.is_empty());
    assert_eq!(ouverte(&affectations(&ent, eleve).await), ids[2]);
}

/// Élève présent sans classe cette année : le fichier lui en donne une.
#[tokio::test]
async fn premiere_classe_d_un_eleve_present() {
    let Some((ent, c)) = labo().await else { return };
    let ids = classes(&ent, c.etablissement_id, &["6R"]).await;
    let nom = nom();
    let lot = apercu(&ent, &c, &nom, "").await;
    let eleve = appliquer(&ent, &c, lot.id).await.lignes[0]
        .eleve_id
        .unwrap();
    let lot = apercu(&ent, &c, &nom, "6R").await;
    let ch = lot.lignes[0].changement_classe.clone().unwrap();
    assert_eq!((ch.avant, ch.decision.as_str()), (None, "appliquer"));
    appliquer(&ent, &c, lot.id).await;
    assert_eq!(ouverte(&affectations(&ent, eleve).await), ids[0]);
}

const ENTETE_PARENTS: &str = "nom;prenom;date_naissance;sexe;ine;classe;resp1_nom;resp1_prenom;resp1_email;resp1_lien;resp1_legal;resp2_nom;resp2_prenom;resp2_email;resp2_lien;resp2_legal\n";

/// Foyers distincts des responsables des élèves donnés.
async fn foyers(ent: &PgEnt, eleves: &[Uuid]) -> i64 {
    sqlx::query_scalar(
        "SELECT count(DISTINCT foyer_id) FROM ent_eleve_lien WHERE eleve_id = ANY($1)",
    )
    .bind(eleves)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn parents_signales_au_meme_foyer_et_separables_avant_validation() {
    let Some((ent, c)) = labo().await else { return };
    let s = nom();
    let parents = format!(
        "Fictif{s};Anne;anne-{s}@exemple.test;mere;oui;Fictif{s};Paul;paul-{s}@exemple.test;pere;oui"
    );
    let (a, ar) = adm(&c);
    let importer = |lignes: String| {
        let body = ImportBody {
            tous_responsables_legaux: false,
            nom_fichier: "parents.csv".into(),
            contenu: format!("{ENTETE_PARENTS}{lignes}"),
        };
        let ent = &ent;
        let etab = c.etablissement_id;
        async move {
            ent.previsualiser_import_for_actor(etab, a, ar, &body)
                .await
                .unwrap()
        }
    };
    let lot = importer(format!(
        "{s};Lou;02/05/2014;F;;;{parents}\n{s};Max;03/06/2012;M;;;{parents}\n"
    ))
    .await;
    assert!(lot.avertissements.iter().any(|x| x.contains("même foyer")));
    assert!(lot
        .lignes
        .iter()
        .all(|l| !l.foyer_parents.as_ref().unwrap().separes));
    let l = choisir(&ent, &c, lot.lignes[0].id, "parents_separer", None)
        .await
        .unwrap();
    assert!(l.foyer_parents.unwrap().separes);
    let relu = ent
        .lot_import_for_actor(c.etablissement_id, a, ar, lot.id)
        .await
        .unwrap();
    assert!(
        relu.lignes
            .iter()
            .all(|l| l.foyer_parents.as_ref().unwrap().separes),
        "la fratrie suit"
    );
    assert!(relu
        .avertissements
        .iter()
        .all(|x| !x.contains("même foyer")));
    let fait = appliquer(&ent, &c, lot.id).await;
    let eleves: Vec<Uuid> = fait.lignes.iter().map(|l| l.eleve_id.unwrap()).collect();
    assert_eq!(
        foyers(&ent, &eleves).await,
        2,
        "un foyer par parent, partagé par la fratrie"
    );
    assert!(choisir(&ent, &c, fait.lignes[0].id, "parents_reunir", None)
        .await
        .is_err());
}

/// Contact non légal importé avant la fermeture d'office : listé, fermé seulement s'il est confirmé.
#[tokio::test]
async fn anciens_contacts_ouverts_listes_puis_fermes_sur_confirmation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let s = nom();
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "contacts.csv".into(),
        contenu: format!(
            "{ENTETE_PARENTS}{s};Lou;02/05/2014;F;;;Voisin{s};Guy;guy-{s}@exemple.test;autre;non;;;;;\n"
        ),
    };
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &body)
        .await
        .unwrap();
    let eleve = appliquer(&ent, &c, lot.id).await.lignes[0]
        .eleve_id
        .unwrap();
    // Le correctif ferme d'office : rien à signaler.
    let avant = ent.contacts_importes_ouverts(etab, a).await.unwrap();
    assert!(avant.iter().all(|x| x.eleve_id != eleve));
    // État d'un import antérieur au correctif : aucune ligne de réglage.
    sqlx::query(
        "DELETE FROM ent_eleve_lien_droit WHERE lien_id IN (SELECT id FROM ent_eleve_lien WHERE eleve_id = $1)",
    )
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let liste = ent.contacts_importes_ouverts(etab, a).await.unwrap();
    let lien = liste
        .iter()
        .find(|x| x.eleve_id == eleve)
        .expect("listé")
        .lien_id;
    assert_eq!(
        ent.fermer_contacts_importes(etab, a, &[]).await.unwrap(),
        0,
        "rien sans confirmation"
    );
    assert_eq!(
        ent.fermer_contacts_importes(etab, a, &[lien])
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.fermer_contacts_importes(etab, a, &[lien])
            .await
            .unwrap(),
        0,
        "rejouable"
    );
    let fermees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve_lien_droit WHERE lien_id = $1 AND NOT accorde",
    )
    .bind(lien)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fermees, 7);
    assert!(
        ent.contacts_importes_ouverts(etab, Uuid::new_v4())
            .await
            .is_err(),
        "droit requis"
    );
}

/// Classe choisie à la main pendant la montée d'année : gardée par le réimport, comme une saisie,
/// alors qu'une montée automatique suit le fichier.
#[tokio::test]
async fn choix_de_montee_garde_par_le_reimport() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let ids = classes(&ent, etab, &["6R", "6S", "6T"]).await;
    let (main, auto) = (nom(), nom());
    let lot = apercu(&ent, &c, &main, "").await;
    let e_main = appliquer(&ent, &c, lot.id).await.lignes[0]
        .eleve_id
        .unwrap();
    let lot = apercu(&ent, &c, &auto, "").await;
    let e_auto = appliquer(&ent, &c, lot.id).await.lignes[0]
        .eleve_id
        .unwrap();
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(ids[0])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (user_id, role) = adm(&c);
    let acteur = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id,
        role,
    };
    ent.ref_affecter_lot_avec_choix(
        &acteur,
        annee,
        &[(e_main, ids[0]), (e_auto, ids[0])],
        false,
        "montee",
        &[e_main].into_iter().collect(),
    )
    .await
    .unwrap();

    let lot = apercu(&ent, &c, &main, "6S").await;
    let ch = lot.lignes[0].changement_classe.clone().unwrap();
    assert_eq!((ch.a_la_main, ch.decision.as_str()), (true, "garder"));
    appliquer(&ent, &c, lot.id).await;
    assert_eq!(ouverte(&affectations(&ent, e_main).await), ids[0]);

    let lot = apercu(&ent, &c, &auto, "6S").await;
    let ch = lot.lignes[0].changement_classe.clone().unwrap();
    assert_eq!((ch.a_la_main, ch.decision.as_str()), (false, "appliquer"));

    // Remplacée à la demande, l'affectation vient du fichier : le fichier suivant peut la suivre.
    let lot = apercu(&ent, &c, &main, "6S").await;
    choisir(&ent, &c, lot.lignes[0].id, "classe_appliquer", None)
        .await
        .unwrap();
    appliquer(&ent, &c, lot.id).await;
    let lot = apercu(&ent, &c, &main, "6T").await;
    assert!(!lot.lignes[0].changement_classe.as_ref().unwrap().a_la_main);
}

/// Frère ou sœur d'abord rejeté puis corrigé : la séparation du couple est reprise.
#[tokio::test]
async fn ligne_corrigee_reprend_la_separation_du_couple() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let s = nom();
    let parents = format!(
        "Fictif{s};Anne;anne-{s}@exemple.test;mere;oui;Fictif{s};Paul;paul-{s}@exemple.test;pere;oui"
    );
    let body = ImportBody {
        tous_responsables_legaux: false,
        nom_fichier: "parents.csv".into(),
        contenu: format!(
            "{ENTETE_PARENTS}{s};Lou;02/05/2014;F;;;{parents}\n{s};Max;31/02/2012;M;;;{parents}\n{s};Zoé;31/02/2010;F;;;{parents}\n"
        ),
    };
    let lot = ent
        .previsualiser_import_for_actor(etab, a, ar, &body)
        .await
        .unwrap();
    choisir(&ent, &c, lot.lignes[0].id, "parents_separer", None)
        .await
        .unwrap();
    let corriger = |ligne: Uuid, date: &str| {
        let b = TraiterLigneBody {
            action: "corriger".into(),
            corrections: [("date_naissance".to_string(), date.to_string())].into(),
        };
        let ent = &ent;
        async move {
            ent.traiter_ligne_import_for_actor(etab, a, ar, ligne, &b)
                .await
                .unwrap()
        }
    };
    // Corrigée avant validation.
    let l = corriger(lot.lignes[1].id, "03/06/2012").await;
    assert!(l.foyer_parents.unwrap().separes);
    let mut eleves: Vec<Uuid> = appliquer(&ent, &c, lot.id)
        .await
        .lignes
        .iter()
        .filter_map(|l| l.eleve_id)
        .collect();
    // Corrigée après validation : créée aussitôt, dans les mêmes deux foyers.
    let l = corriger(lot.lignes[2].id, "04/07/2010").await;
    assert_eq!(l.statut, "creee");
    eleves.push(l.eleve_id.unwrap());
    assert_eq!(eleves.len(), 3);
    assert_eq!(foyers(&ent, &eleves).await, 2);
}
