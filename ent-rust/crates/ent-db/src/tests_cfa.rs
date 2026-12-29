//! Socle 51 : financement OPCO, certificat, récapitulatif employeur, réclamations et exports, contre la base locale (feature `labo`).

use super::*;
use crate::cfa_financement::NouveauBareme;
use crate::postbac_pba7::NouveauContrat;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn siret_valide() -> String {
    loop {
        let n = Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if domain_eleve::siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

async fn apprenant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Cfa{nom}"),
        prenom: "Noé".into(),
        ine: None,
        sexe: Some("M".into()),
        date_naissance: NaiveDate::from_ymd_opt(2005, 4, 2),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(domain_eleve::horloge::jour_paris() - Duration::days(500)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

pub(crate) async fn contrat(
    ent: &PgEnt,
    etab: Uuid,
    acteur: Uuid,
    source: &str,
    diplome: &str,
) -> Uuid {
    let eleve = apprenant(ent, etab).await;
    let (siret, employeur) = (siret_valide(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier SARL',$3,$4)")
        .bind(employeur)
        .bind(etab)
        .bind(&siret)
        .bind(acteur)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let debut = domain_eleve::horloge::jour_paris() - Duration::days(400);
    ent.contrat_enregistrer(
        etab,
        acteur,
        "direction",
        &NouveauContrat {
            eleve_id: eleve,
            source: source.into(),
            reference_source: None,
            employeur_entreprise_id: employeur,
            siret_execution: siret,
            diplome_code: diplome.into(),
            rncp_code: None,
            opco_code: None,
            debut,
            fin: debut + Duration::days(729),
            debut_formation: Some(debut),
            numero_depot: Some(format!(
                "DEP-{}",
                &Uuid::new_v4().simple().to_string()[..10]
            )),
            etat_initial: "en_cours".into(),
            duree_derogatoire: false,
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn prise_en_charge_factures_certificat_et_exports() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let role = "direction";
    donner(&ent, etab, dir, &["apprentissage.contrats"]).await;
    let diplome = format!("D{}", &Uuid::new_v4().simple().to_string()[..10]);
    // Sans le droit dédié, rien.
    assert!(matches!(
        ent.npec_lister(etab, dir, role).await,
        Err(EntDbError::Forbidden)
    ));
    donner(
        &ent,
        etab,
        dir,
        &["apprentissage.financement", "apprentissage.certifier"],
    )
    .await;

    let copie = contrat(&ent, etab, dir, "cfa_externe", &diplome).await;
    let cid = contrat(&ent, etab, dir, "scolia", &diplome).await;
    let bareme = NouveauBareme {
        diplome_code: diplome.clone(),
        branche_code: String::new(),
        montant_annuel_centimes: 800_000,
        du: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
        au: None,
        reference: None,
    };
    assert!(
        ent.opco_prendre_en_charge(etab, dir, role, cid, "")
            .await
            .is_err(),
        "sans barème"
    );
    ent.npec_enregistrer(etab, dir, role, &bareme)
        .await
        .unwrap();
    assert!(
        ent.npec_enregistrer(etab, dir, role, &bareme)
            .await
            .is_err(),
        "barème qui chevauche"
    );
    assert!(
        ent.opco_prendre_en_charge(etab, dir, role, copie, "")
            .await
            .is_err(),
        "contrat d'un CFA partenaire"
    );
    ent.opco_prendre_en_charge(etab, dir, role, cid, "")
        .await
        .unwrap();
    assert!(
        ent.opco_prendre_en_charge(etab, dir, role, cid, "")
            .await
            .is_err(),
        "une seule prise en charge"
    );

    let d = ent.opco_dossier(etab, dir, role, cid).await.unwrap();
    assert_eq!(d.total_du_centimes, 1_600_000);
    assert_eq!(
        d.echeances.iter().map(|e| e.montant_centimes).sum::<i64>(),
        1_600_000
    );
    assert!(!d.a_recalculer);

    // La première année est échue : quatre échéances ; la seconde n'a que ce qui est arrivé à date.
    let (emises, retenues) = ent.opco_facturer_tout(etab, dir, role).await.unwrap();
    assert!(emises >= 5, "{emises} {retenues:?}");
    let factures = ent.opco_factures(etab, dir, role).await.unwrap();
    let f = factures
        .iter()
        .find(|f| f.contrat_id == cid && f.montant_centimes == 320_000)
        .expect("40 % de 800 000");
    assert!(f.numero.starts_with("CFA-") && f.statut == "emise");
    assert!(ent
        .opco_facture_pdf(etab, dir, role, f.id)
        .await
        .unwrap()
        .starts_with(b"%PDF"));

    let jour = domain_eleve::horloge::jour_paris();
    assert!(
        ent.opco_suivi(
            etab,
            dir,
            role,
            f.id,
            "encaissement",
            jour,
            Some(400_000),
            None
        )
        .await
        .is_err(),
        "trop-perçu"
    );
    ent.opco_suivi(
        etab,
        dir,
        role,
        f.id,
        "rejet",
        jour,
        None,
        Some("pièce manquante"),
    )
    .await
    .unwrap();
    ent.opco_suivi(etab, dir, role, f.id, "rejet_traite", jour, None, None)
        .await
        .unwrap();
    ent.opco_suivi(
        etab,
        dir,
        role,
        f.id,
        "encaissement",
        jour,
        Some(320_000),
        None,
    )
    .await
    .unwrap();
    let f2 = ent
        .opco_factures(etab, dir, role)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == f.id)
        .unwrap();
    assert_eq!(f2.statut, "reglee");
    // Une facture ne se réécrit pas.
    assert!(
        sqlx::query("UPDATE ent_opco_facture SET montant_centimes = 1 WHERE id = $1")
            .bind(f.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    let debut = jour - Duration::days(400);
    let cert = ent
        .certificat_signer(etab, dir, role, cid, debut, jour)
        .await
        .unwrap();
    assert!(
        ent.certificat_signer(etab, dir, role, cid, debut, jour + Duration::days(1))
            .await
            .is_err(),
        "jours futurs"
    );
    assert!(ent
        .certificat_pdf(etab, dir, role, cert)
        .await
        .unwrap()
        .starts_with(b"%PDF"));

    let sifa = ent.export_sifa(etab, dir, role, jour.year()).await.unwrap();
    assert!(sifa.lines().next().unwrap().contains("siret_employeur"));
    assert!(ent
        .export_bpf(etab, dir, role, jour.year())
        .await
        .unwrap()
        .contains("produits_opco_encaisses"));
}

#[tokio::test]
async fn recap_employeur_et_reclamations() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let role = "direction";
    donner(
        &ent,
        etab,
        dir,
        &["apprentissage.contrats", "apprentissage.financement"],
    )
    .await;
    let cid = contrat(&ent, etab, dir, "scolia", "BTS-REC").await;
    let jour = domain_eleve::horloge::jour_paris();
    let lundi = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()) + 7);
    assert!(
        ent.recap_preparer(etab, dir, role, cid, lundi + Duration::days(1))
            .await
            .is_err(),
        "pas un lundi"
    );
    let r = ent
        .recap_preparer(etab, dir, role, cid, lundi)
        .await
        .unwrap();
    assert_eq!(
        ent.recap_preparer(etab, dir, role, cid, lundi)
            .await
            .unwrap(),
        r,
        "refait tant qu'il n'est pas validé"
    );
    assert!(
        ent.recap_valider(etab, dir, role, r).await.is_err(),
        "délai d'aperçu de 24 h"
    );
    let mut reglage = ent.opco_reglage(etab, dir, role).await.unwrap();
    reglage.delai_recap_heures = 0;
    ent.opco_reglage_enregistrer(etab, dir, role, &reglage)
        .await
        .unwrap();
    ent.recap_valider(etab, dir, role, r).await.unwrap();
    assert!(
        ent.recap_preparer(etab, dir, role, cid, lundi)
            .await
            .is_err(),
        "figé"
    );
    assert_eq!(
        ent.recaps_contrat(etab, dir, role, cid)
            .await
            .unwrap()
            .len(),
        1
    );
    reglage.delai_recap_heures = 24;
    ent.opco_reglage_enregistrer(etab, dir, role, &reglage)
        .await
        .unwrap();

    let id = ent
        .reclamation_creer(etab, dir, role, jour, "employeur", "Planning reçu tard")
        .await
        .unwrap();
    ent.reclamation_traiter(etab, dir, role, id, "Calendrier renvoyé", Some(jour))
        .await
        .unwrap();
    assert!(
        ent.reclamation_traiter(etab, dir, role, id, "encore", None)
            .await
            .is_err(),
        "close"
    );
    ent.apprentis_sans_employeur(etab, dir, role).await.unwrap();
}

#[tokio::test]
async fn rupture_avoir_maintien_et_ecritures() {
    use ent_types::comptabilite::{ComptabiliserFinancesBody, CreerEntiteBody, OuvrirExerciceBody};
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let role = "direction";
    donner(
        &ent,
        etab,
        dir,
        &[
            "apprentissage.contrats",
            "apprentissage.financement",
            "apprentissage.certifier",
            "comptabilite.parametrer",
            "comptabilite.saisir",
        ],
    )
    .await;
    let jour = domain_eleve::horloge::jour_paris();
    let diplome = format!("D{}", &Uuid::new_v4().simple().to_string()[..10]);
    ent.npec_enregistrer(
        etab,
        dir,
        role,
        &NouveauBareme {
            diplome_code: diplome.clone(),
            branche_code: String::new(),
            montant_annuel_centimes: 800_000,
            du: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            au: None,
            reference: None,
        },
    )
    .await
    .unwrap();
    let cid = contrat(&ent, etab, dir, "scolia", &diplome).await;
    ent.opco_prendre_en_charge(etab, dir, role, cid, "")
        .await
        .unwrap();
    ent.opco_facturer_tout(etab, dir, role).await.unwrap();
    ent.opco_participation(etab, dir, role, cid, 20_000)
        .await
        .unwrap();
    ent.opco_participation(etab, dir, role, cid, 25_000)
        .await
        .unwrap();
    ent.opco_facturer_tout(etab, dir, role).await.unwrap();
    assert!(
        ent.opco_participation(etab, dir, role, cid, 30_000)
            .await
            .is_err(),
        "participation déjà facturée"
    );

    // Règlement saisi à tort puis annulé.
    let f = ent
        .opco_factures(etab, dir, role)
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.contrat_id == cid && f.montant_centimes == 320_000)
        .unwrap();
    let suivi = |nature: &'static str, le, m, motif: Option<&'static str>| {
        ent.opco_suivi(etab, dir, role, f.id, nature, le, m, motif)
    };
    assert!(
        suivi("encaissement", jour + Duration::days(1), Some(1), None)
            .await
            .is_err(),
        "date future"
    );
    suivi("encaissement", jour, Some(320_000), None)
        .await
        .unwrap();
    assert!(suivi("encaissement_annule", jour, Some(320_000), None)
        .await
        .is_err());
    suivi(
        "encaissement_annule",
        jour,
        Some(320_000),
        Some("erreur de saisie"),
    )
    .await
    .unwrap();
    suivi("encaissement", jour, Some(100_000), None)
        .await
        .unwrap();
    let apres = ent
        .opco_factures(etab, dir, role)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == f.id)
        .unwrap();
    assert_eq!(
        (apres.encaisse_centimes, apres.statut.as_str()),
        (100_000, "partielle")
    );

    // Rupture : avoir au prorata des jours, puis maintien en formation.
    let rupture = jour - Duration::days(300);
    ent.contrat_rompre(
        etab,
        dir,
        role,
        cid,
        rupture,
        Some("accord"),
        Uuid::new_v4(),
    )
    .await
    .unwrap();
    assert!(
        ent.opco_dossier(etab, dir, role, cid)
            .await
            .unwrap()
            .a_recalculer
    );
    ent.opco_recalculer(etab, dir, role, cid).await.unwrap();
    ent.opco_facturer_tout(etab, dir, role).await.unwrap();
    ent.certificat_signer(etab, dir, role, cid, jour - Duration::days(400), rupture)
        .await
        .unwrap();
    ent.opco_facturer_tout(etab, dir, role).await.unwrap();
    let factures = ent.opco_factures(etab, dir, role).await.unwrap();
    let avoir = factures
        .iter()
        .find(|x| x.contrat_id == cid && x.montant_centimes < 0)
        .expect("avoir de la différence");
    assert!(ent
        .opco_facture_pdf(etab, dir, role, avoir.id)
        .await
        .unwrap()
        .starts_with(b"%PDF"));
    ent.maintien_enregistrer(etab, dir, role, cid, None, None)
        .await
        .unwrap();
    let d = ent.opco_dossier(etab, dir, role, cid).await.unwrap();
    assert!(!d.a_recalculer);
    assert!(d.total_du_centimes > 0 && d.total_du_centimes < 800_000);
    let m = d.maintien.expect("maintien relu");
    assert_eq!((m.date_examen, m.fin_constatee), (None, None));
    assert!(m.jusqu_au.is_some_and(|j| j > rupture));
    assert!(ent
        .attestation_presence_pdf(etab, dir, role, cid)
        .await
        .unwrap()
        .starts_with(b"%PDF"));

    // Écritures comptables, une seule fois.
    let maintenant = chrono::Utc::now();
    let _ = ent
        .cg_creer_entite_a(
            etab,
            dir,
            role,
            &CreerEntiteBody {
                raison_sociale: "OGEC de test".into(),
                siren: None,
                regime: None,
                seuil_double_validation_centimes: None,
            },
            maintenant,
        )
        .await;
    let an = if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    };
    let _ = ent
        .cg_ouvrir_exercice_a(
            etab,
            dir,
            role,
            &OuvrirExerciceBody {
                du: NaiveDate::from_ymd_opt(an, 9, 1).unwrap(),
                au: NaiveDate::from_ymd_opt(an + 1, 8, 31).unwrap(),
            },
            maintenant,
        )
        .await;
    let periode = ComptabiliserFinancesBody { du: jour, au: jour };
    let r = ent
        .cg_comptabiliser_finances_a(etab, dir, role, &periode, maintenant)
        .await
        .unwrap();
    let refus_cfa: Vec<_> = r
        .refuses
        .iter()
        .filter(|x| x.type_fait.ends_with("_cfa"))
        .collect();
    assert!(refus_cfa.is_empty(), "{refus_cfa:?}");
    let compter = || async {
        sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type LIKE '%\\_cfa'",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
        .0
    };
    let n = compter().await;
    assert!(n >= 3, "{n}");
    ent.cg_comptabiliser_finances_a(etab, dir, role, &periode, maintenant)
        .await
        .unwrap();
    assert_eq!(compter().await, n);
}

#[tokio::test]
async fn recap_signale_rectifie_lien_maitre_et_cloisonnement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let role = "direction";
    donner(
        &ent,
        etab,
        dir,
        &["apprentissage.contrats", "apprentissage.financement"],
    )
    .await;
    let cid = contrat(&ent, etab, dir, "scolia", "BTS-REC").await;
    let (eleve,): (Uuid,) =
        sqlx::query_as("SELECT eleve_id FROM ent_apprentissage_contrat WHERE id = $1")
            .bind(cid)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let apprenti = cast.cpe.user_id;
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(apprenti)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(apprenti)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let jour = domain_eleve::horloge::jour_paris();
    let courant = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()));
    assert!(
        ent.recap_preparer(etab, dir, role, cid, courant)
            .await
            .is_err(),
        "semaine en cours"
    );
    let lundi = courant - Duration::days(7);
    let r = ent
        .recap_preparer(etab, dir, role, cid, lundi)
        .await
        .unwrap();
    let mut reglage = ent.opco_reglage(etab, dir, role).await.unwrap();
    reglage.delai_recap_heures = 0;
    ent.opco_reglage_enregistrer(etab, dir, role, &reglage)
        .await
        .unwrap();

    assert!(
        ent.mon_recap_signaler(etab, cast.parent_lea.user_id, r, "pas à moi")
            .await
            .is_err(),
        "compte d'un autre"
    );
    ent.mon_recap_signaler(etab, apprenti, r, "j'étais là")
        .await
        .unwrap();
    assert!(
        ent.recap_valider(etab, dir, role, r).await.is_err(),
        "signalé"
    );
    assert!(
        ent.recap_valider(Uuid::new_v4(), dir, role, r)
            .await
            .is_err(),
        "autre établissement"
    );

    let maitre = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,'Martin','Paul','paul@exemple.test')")
        .bind(maitre)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.maitre_declarer(etab, dir, role, cid, maitre, jour - Duration::days(30))
        .await
        .unwrap();
    let (_, jeton) = ent
        .lien_ouvrir(etab, dir, role, cid, maitre, 30)
        .await
        .unwrap();
    assert!(
        ent.lien_recaps(&jeton).await.unwrap().is_empty(),
        "non validé invisible"
    );

    ent.recap_preparer(etab, dir, role, cid, lundi)
        .await
        .unwrap();
    ent.recap_valider(etab, dir, role, r).await.unwrap();
    assert_eq!(ent.lien_recaps(&jeton).await.unwrap().len(), 1);

    // L'appel est corrigé après coup : rectificatif, et l'employeur ne lit que la dernière version validée.
    sqlx::query(
        "INSERT INTO ent_alternance_exception (id, etablissement_id, eleve_id, jour, lieu, motif, cree_par_user_id) \
         VALUES (gen_random_uuid(), $1, $2, $3, 'centre', 'essai', $4)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_asd_demi_journee (etablissement_id, eleve_id, jour, periode, minutes_manquees, minutes_non_justifiees, \
            seances_manquees, seances_non_justifiees, regle_valide_du, definition, seuil_minutes, coupure, coupure_source, calendrier_source, compte, non_justifiee, raison) \
         VALUES ($1, $2, $3, 'matin', 180, 180, 1, 1, $3, 'une_seance', 60, '12:00', 'regle', 'repli', true, true, 'compte')",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let v2 = ent
        .recap_preparer(etab, dir, role, cid, lundi)
        .await
        .unwrap();
    assert_ne!(v2, r);
    ent.recap_valider(etab, dir, role, v2).await.unwrap();
    let accueil = ent.lien_accueil(&jeton).await.unwrap();
    assert!(!accueil.apprenti.is_empty() && accueil.debut < accueil.fin);
    assert!(ent.lien_accueil("jeton-invente").await.is_err());
    let lus = ent.lien_recaps(&jeton).await.unwrap();
    assert_eq!((lus.len(), lus[0].id, lus[0].lignes.len()), (1, v2, 1));

    // Dépôt refusé après la prise en charge : plus rien ne se facture.
    let branche = format!("B{}", &Uuid::new_v4().simple().to_string()[..8]);
    ent.npec_enregistrer(
        etab,
        dir,
        role,
        &NouveauBareme {
            diplome_code: "BTS-REC".into(),
            branche_code: branche.clone(),
            montant_annuel_centimes: 800_000,
            du: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
            au: None,
            reference: None,
        },
    )
    .await
    .unwrap();
    ent.opco_prendre_en_charge(etab, dir, role, cid, &branche)
        .await
        .unwrap();
    let attendues = |l: Vec<crate::cfa_financement::EcheanceAFacturer>| {
        l.into_iter()
            .filter(|e| e.contrat_id == cid)
            .collect::<Vec<_>>()
    };
    let avant = attendues(ent.opco_a_facturer(etab, dir, role).await.unwrap());
    assert!(!avant.is_empty());
    sqlx::query("UPDATE ent_apprentissage_contrat SET etat = 'refuse_depot' WHERE id = $1")
        .bind(cid)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(attendues(ent.opco_a_facturer(etab, dir, role).await.unwrap()).is_empty());
    assert!(ent
        .opco_facturer(etab, dir, role, avant[0].id)
        .await
        .is_err());
    reglage.delai_recap_heures = 24;
    ent.opco_reglage_enregistrer(etab, dir, role, &reglage)
        .await
        .unwrap();
}
