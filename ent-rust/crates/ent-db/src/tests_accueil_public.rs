//! Rendez-vous d'inscription et portes ouvertes, contre la base locale (feature `labo`).

use chrono::{Duration, Utc};
use ent_types::accueil_public::*;
use uuid::Uuid;

use super::tests_inscriptions::{adm, courriels_vers, labo, verifier};
use super::*;

/// Les deux parcours vident la même file d'envois : l'un expédierait les messages de l'autre, et le lien attendu
/// disparaîtrait de son carnet d'essai. Ils passent donc l'un après l'autre.
static SERIE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn mail(p: &str) -> String {
    format!("{p}-{}@exemple.test", Uuid::new_v4().simple())
}

/// Dernier lien secret envoyé à cette adresse.
fn lien(ent: &PgEnt, email: &str) -> String {
    ent.mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .filter(|(to, _, _)| to == email)
        .find_map(|(_, _, corps)| {
            corps
                .split_once("#lien=")
                .map(|(_, r)| r.chars().take_while(char::is_ascii_hexdigit).collect())
        })
        .expect("aucun lien envoyé")
}

async fn envoyer(ent: &PgEnt) {
    ent.expedier_envois_accueil_public(500).await.unwrap();
}

fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> String {
    r.expect_err("un refus était attendu").to_string()
}

#[tokio::test]
async fn rendez_vous_de_bout_en_bout() {
    let _serie = SERIE.lock().await;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let code = format!("college-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let d = ent
        .regler_rdv_insc_direction_for_actor(
            etab,
            a,
            ar,
            &RdvDirectionBody {
                code: code.clone(),
                libelle: "Collège".into(),
                actif: true,
                motif: "Rendez-vous d'inscription".into(),
                lieu: "Bureau 2".into(),
                destinataires: vec![mail("direction")],
                horizon_jours: 90,
                delai_min_heures: 24,
                annulation_min_heures: 48,
                reconfirmation_jours: 7,
                dossier_obligatoire: false,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let jour = (Utc::now() + Duration::days(10)).date_naive();
    let grille = RdvGenererBody {
        jour,
        de: "09:00".into(),
        a: "10:00".into(),
        duree_min: 30,
        capacite: None,
        hote: String::new(),
        semaines_de_plus: 0,
    };
    let n = ent
        .generer_rdv_insc_creneaux_for_actor(etab, a, ar, d.id, &grille)
        .await
        .unwrap();
    assert_eq!(n, 2);
    // Rejouer la même grille n'ajoute rien.
    assert_eq!(
        ent.generer_rdv_insc_creneaux_for_actor(etab, a, ar, d.id, &grille)
            .await
            .unwrap(),
        0
    );
    let libres = ent.rdv_insc_creneaux_libres(etab, &code).await.unwrap();
    assert_eq!(libres.len(), 2);

    let famille = mail("famille");
    let jeton = verifier(&ent, etab, &famille).await;
    let demande = |creneau: Uuid, prenom: &str| RdvReserverBody {
        direction: code.clone(),
        creneau_id: creneau,
        eleve_prenom: prenom.into(),
        eleve_nom: "Martin".into(),
        niveau: "6e".into(),
        ..Default::default()
    };
    ent.reserver_rdv_insc(etab, &jeton, &demande(libres[0].id, "Lou"))
        .await
        .unwrap();
    // Créneau pris par un autre ; même enfant deux fois.
    let autre = mail("autre");
    let j2 = verifier(&ent, etab, &autre).await;
    assert!(refus(
        ent.reserver_rdv_insc(etab, &j2, &demande(libres[0].id, "Sam"))
            .await
    )
    .contains("vient d'être pris"));
    assert!(refus(
        ent.reserver_rdv_insc(etab, &jeton, &demande(libres[1].id, "Lou"))
            .await
    )
    .contains("déjà prévu"));
    // Sans jeton vérifié, rien.
    assert!(ent.rdv_insc_espace(etab, "faux").await.is_err());

    envoyer(&ent).await;
    assert!(courriels_vers(&ent, &famille) >= 1);
    let secret = lien(&ent, &famille);
    assert_eq!(
        ent.rdv_insc_par_lien(etab, &secret).await.unwrap().statut,
        "confirme"
    );
    ent.deplacer_rdv_insc_par_lien(etab, &secret, libres[1].id)
        .await
        .unwrap();
    assert_eq!(
        ent.rdv_insc_creneaux_libres(etab, &code)
            .await
            .unwrap()
            .len(),
        1
    );

    // Équipe : la direction demande un autre créneau, la famille rechoisit par le lien.
    let liste = ent
        .rdv_insc_liste_for_actor(etab, a, ar, "Martin", false)
        .await
        .unwrap();
    let rdv = liste.iter().find(|r| r.email == famille).unwrap();
    ent.agir_rdv_insc_for_actor(
        etab,
        a,
        ar,
        rdv.id,
        &RdvActionBody {
            action: "replanifier".into(),
            message: "Réunion imprévue".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.rdv_insc_creneaux_libres(etab, &code)
            .await
            .unwrap()
            .len(),
        1,
        "l'établissement n'est pas libre à cette heure : le créneau ne revient pas en ligne"
    );
    // Rouvert puis pris par une autre famille : l'ancien rendez-vous ne se confirme plus à cette heure.
    ent.fermer_rdv_insc_creneau_for_actor(etab, a, ar, libres[1].id, false)
        .await
        .unwrap();
    ent.reserver_rdv_insc(etab, &j2, &demande(libres[1].id, "Sam"))
        .await
        .unwrap();
    let confirmer = RdvActionBody {
        action: "confirmer".into(),
        ..Default::default()
    };
    assert!(refus(
        ent.agir_rdv_insc_for_actor(etab, a, ar, rdv.id, &confirmer)
            .await
    )
    .contains("vient d'être pris"));
    envoyer(&ent).await;
    let secret = lien(&ent, &famille);
    ent.deplacer_rdv_insc_par_lien(etab, &secret, libres[0].id)
        .await
        .unwrap();
    ent.reconfirmer_rdv_insc_par_lien(etab, &secret)
        .await
        .unwrap();
    ent.annuler_rdv_insc_par_lien(etab, &secret).await.unwrap();
    assert!(refus(ent.annuler_rdv_insc_par_lien(etab, &secret).await).contains("plus être annulé"));
    // Un lien d'un autre établissement ne vaut rien ici.
    assert!(ent
        .rdv_insc_par_lien(Uuid::new_v4(), &secret)
        .await
        .is_err());
    // Passé la durée de conservation, les rendez-vous et leurs liens sont effacés.
    sqlx::query(
        "UPDATE ent_rdv_insc SET debut = now() - interval '2 years', fin = now() - interval '2 years'
          WHERE etablissement_id = $1 AND direction_id = $2",
    )
    .bind(etab)
    .bind(d.id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.purger_accueil_public().await.unwrap() >= 1);
    assert!(ent.rdv_insc_par_lien(etab, &secret).await.is_err());
    // Un professeur ne gère rien.
    assert!(matches!(
        ent.rdv_insc_liste_for_actor(etab, c.prof.user_id, "prof", "", false)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn portes_ouvertes_de_bout_en_bout() {
    let _serie = SERIE.lock().await;
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let jour = (Utc::now() + Duration::days(20)).date_naive();
    let e = ent
        .regler_po_edition_for_actor(
            etab,
            a,
            ar,
            None,
            &PoEditionBody {
                titre: "Portes ouvertes".into(),
                jour,
                max_personnes: 4,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    ent.generer_po_creneaux_for_actor(
        etab,
        a,
        ar,
        e.id,
        &PoGrilleBody {
            de: "09:00".into(),
            a: "10:00".into(),
            duree_min: 30,
            cycles: vec![PoCyclePlaces {
                cycle: "Collège".into(),
                places: 1,
            }],
        },
    )
    .await
    .unwrap();
    ent.statut_po_edition_for_actor(etab, a, ar, e.id, "ouverte")
        .await
        .unwrap();
    // Une autre édition ouverte laissée par un test précédent ne doit pas gêner : on lit le planning de la nôtre.
    let planning = ent.po_planning_for_actor(etab, a, ar, e.id).await.unwrap();
    let (c1, c2) = (planning.creneaux[0].id, planning.creneaux[1].id);
    let visiteur = mail("visiteur");
    let saisie = |creneau: Uuid, email: &str| PoInscriptionBody {
        creneau_id: creneau,
        nom: "Durand".into(),
        email: email.into(),
        nb_personnes: 2,
        ..Default::default()
    };
    ent.inscrire_po(etab, &saisie(c1, &visiteur)).await.unwrap();
    // Même adresse : pas de doublon, la confirmation repart.
    ent.inscrire_po(etab, &saisie(c2, &visiteur)).await.unwrap();
    // Robot : réponse normale, rien n'est écrit.
    let mut robot = saisie(c2, &mail("robot"));
    robot.site_web = "http://spam".into();
    ent.inscrire_po(etab, &robot).await.unwrap();
    assert!(refus(ent.inscrire_po(etab, &saisie(c1, &mail("tard"))).await).contains("complet"));
    // L'accueil ajoute au-delà des places.
    ent.ajouter_po_accueil_for_actor(etab, a, ar, &saisie(c1, ""))
        .await
        .unwrap();
    let planning = ent.po_planning_for_actor(etab, a, ar, e.id).await.unwrap();
    assert_eq!(planning.creneaux[0].visiteurs.len(), 2);
    assert_eq!(planning.creneaux[1].visiteurs.len(), 0);

    envoyer(&ent).await;
    let secret = lien(&ent, &visiteur);
    ent.changer_po_par_lien(etab, &secret, c2).await.unwrap();
    assert_eq!(ent.po_par_lien(etab, &secret).await.unwrap().creneau_id, c2);
    // Pas d'avis avant la journée.
    let avis = PoAvisBody {
        jeton: secret.clone(),
        note: 9,
        commentaire: "Très bien".into(),
    };
    assert!(ent.donner_avis_po(etab, &avis).await.is_err());
    ent.affecter_po_for_actor(
        etab,
        a,
        ar,
        c2,
        &PoAffectationBody {
            role: "ambassadeur".into(),
            nom: "Inès".into(),
        },
    )
    .await
    .unwrap();
    let pdf = ent
        .po_planning_pdf_for_actor(etab, a, ar, e.id)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(ent
        .po_export_for_actor(etab, a, ar, e.id)
        .await
        .unwrap()
        .contains("Durand"));
    // La date change : les inscrits reçoivent la nouvelle.
    envoyer(&ent).await;
    let avant = courriels_vers(&ent, &visiteur);
    let mut reglages = ent
        .po_planning_for_actor(etab, a, ar, e.id)
        .await
        .unwrap()
        .edition
        .reglages;
    reglages.jour = jour + Duration::days(7);
    reglages.conservation_mois = 6;
    ent.regler_po_edition_for_actor(etab, a, ar, Some(e.id), &reglages)
        .await
        .unwrap();
    envoyer(&ent).await;
    assert_eq!(courriels_vers(&ent, &visiteur), avant + 1);
    let copie = ent
        .reconduire_po_for_actor(
            etab,
            a,
            ar,
            e.id,
            &PoReconduireBody {
                jour: jour + Duration::days(365),
                titre: "Portes ouvertes suivantes".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(copie.inscrits, 0);
    assert_eq!(copie.reglages.conservation_mois, 6);
    assert_eq!(
        ent.po_planning_for_actor(etab, a, ar, copie.id)
            .await
            .unwrap()
            .creneaux
            .len(),
        2
    );
    ent.statut_po_edition_for_actor(etab, a, ar, e.id, "archivee")
        .await
        .unwrap();
    assert!(ent
        .statut_po_edition_for_actor(etab, a, ar, e.id, "ouverte")
        .await
        .is_err());
}

#[tokio::test]
async fn portes_ouvertes_refusent_un_creneau_passe_au_changement_par_lien() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = adm(&c);
    let e = ent
        .regler_po_edition_for_actor(
            etab,
            a,
            ar,
            None,
            &PoEditionBody {
                titre: "Portes ouvertes du jour".into(),
                jour: ent.aujourdhui_etablissement(etab).await.unwrap(),
                max_personnes: 4,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    for (de, a_h) in [("00:00", "00:05"), ("23:50", "23:59")] {
        ent.generer_po_creneaux_for_actor(
            etab,
            a,
            ar,
            e.id,
            &PoGrilleBody {
                de: de.into(),
                a: a_h.into(),
                duree_min: 5,
                cycles: vec![PoCyclePlaces {
                    cycle: "Collège".into(),
                    places: 5,
                }],
            },
        )
        .await
        .unwrap();
    }
    ent.statut_po_edition_for_actor(etab, a, ar, e.id, "ouverte")
        .await
        .unwrap();
    let planning = ent.po_planning_for_actor(etab, a, ar, e.id).await.unwrap();
    let (passe, tard) = (planning.creneaux[0].id, planning.creneaux[1].id);
    let visiteur = mail("retardataire");
    ent.inscrire_po(
        etab,
        &PoInscriptionBody {
            creneau_id: tard,
            nom: "Martin".into(),
            email: visiteur.clone(),
            nb_personnes: 1,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    envoyer(&ent).await;
    let secret = lien(&ent, &visiteur);
    assert!(refus(ent.changer_po_par_lien(etab, &secret, passe).await).contains("passé"));
}
