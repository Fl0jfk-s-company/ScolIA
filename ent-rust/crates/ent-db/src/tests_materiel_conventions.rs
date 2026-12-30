//! Socle 44, lot RM9 (migrations 7491, 7492). Contre la base locale de test (feature `labo`).

use crate::materiel_conventions::regles;
use crate::materiel_conventions_preventif::suivante;
use crate::tests_edt_t1_t2::creer_salle;
use crate::tests_voyages_v0d::cadre;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_auth::Role;
use ent_types::materiel_conventions::*;

fn h(x: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(x, 0, 0).unwrap()
}

#[test]
fn dates_et_echeances() {
    let lundi = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
    assert_eq!(
        regles::premiere_date(lundi, lundi + Duration::days(30), 3),
        Some(lundi + Duration::days(2))
    );
    assert_eq!(regles::premiere_date(lundi, lundi, 3), None);
    assert!(regles::couvre((1, h(18), h(21)), lundi, h(19), h(20)));
    assert!(!regles::couvre((1, h(18), h(21)), lundi, h(17), h(20)));
    assert_eq!(
        suivante(lundi, 30, lundi + Duration::days(65)),
        lundi + Duration::days(90)
    );
}

#[tokio::test]
async fn convention_signature_et_reservation() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let salle = creer_salle(&c.ent, c.etab, c.dir, "CONV-1").await;
    let du = jour + Duration::days(7);
    let saisie = ConventionSaisieDto {
        tiers_nom: "Association du quartier".into(),
        tiers_contact: None,
        objet: "Cours du soir".into(),
        du,
        au: du + Duration::days(20),
        collectivite: Some("Département".into()),
        avis_ca_reference: None,
        assurance_reference: Some("POL-1".into()),
        assurance_fin: Some(du + Duration::days(60)),
        conditions: None,
        document_ref: None,
    };
    assert!(c.ent.convention_creer(&prof, saisie.clone()).await.is_err());
    let v = c.ent.convention_creer(&dir, saisie.clone()).await.unwrap();
    let creneau = ConventionCreneauSaisieDto {
        salle_id: salle,
        jour_semaine: du.weekday().number_from_monday() as i16,
        heure_debut: h(18),
        heure_fin: h(20),
    };
    c.ent
        .convention_creneau_ajouter(&dir, v.id, creneau)
        .await
        .unwrap();
    // Public sans avis du conseil d'administration : refus de signer, et donc de réserver (R-RM30).
    assert!(c
        .ent
        .convention_signer(&dir, v.id, v.version)
        .await
        .is_err());
    let ponctuelle = ConventionPonctuelleDto {
        salle_id: salle,
        jour: du,
        heure_debut: h(18),
        heure_fin: h(19),
    };
    assert!(c
        .ent
        .convention_reserver_ponctuel(&dir, v.id, ponctuelle)
        .await
        .is_err());
    let mut reglage = c.ent.conventions_tableau(&dir).await.unwrap().reglage;
    reglage.secteur = "prive".into();
    c.ent.conventions_regler(&dir, reglage).await.unwrap();
    let r = c
        .ent
        .convention_signer(&dir, v.id, v.version)
        .await
        .unwrap();
    assert_eq!((r.reservees, r.conflits.len()), (3, 0));
    let r = c.ent.convention_reserver(&dir, v.id).await.unwrap();
    assert_eq!((r.reservees, r.conflits.len()), (0, 0));
    let version = c.ent.conventions_tableau(&dir).await.unwrap().conventions[0].version;
    let n = c
        .ent
        .convention_resilier(
            &dir,
            v.id,
            ConventionVersionDto {
                version,
                motif: Some("Fin anticipée".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 3);
}

#[tokio::test]
async fn preventif_une_demande_par_echeance() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    c.ent
        .preventif_creer(
            &dir,
            PreventifSaisieDto {
                libelle: "Filtres des vidéoprojecteurs".into(),
                bien_id: None,
                lieu_libelle: Some("Bâtiment A".into()),
                periodicite_jours: 90,
                prochaine_le: jour,
                responsable_user_id: None,
                consigne: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(c.ent.preventif_passage_a(c.etab, jour).await.unwrap(), 1);
    assert_eq!(c.ent.preventif_passage_a(c.etab, jour).await.unwrap(), 0);
    let p = &c.ent.preventif_tableau(&dir).await.unwrap().plans[0];
    assert!(p.en_attente);
    assert_eq!(p.prochaine_le, jour + Duration::days(90));
    // Tant que la demande est ouverte, l'échéance suivante n'en crée pas une seconde.
    assert_eq!(
        c.ent
            .preventif_passage_a(c.etab, jour + Duration::days(90))
            .await
            .unwrap(),
        0
    );
}
