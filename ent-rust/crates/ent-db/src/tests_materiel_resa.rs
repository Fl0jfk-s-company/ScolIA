//! Socle 44, lot RM3 (migration 7486). Contre la base locale de test (feature `labo`).

use crate::materiel_m1::{BienSaisie, EtatSaisie};
use crate::materiel_m3::{ReservableSaisie, ReservationSaisie};
use crate::tests_voyages_v0d::cadre;
use chrono::{Duration, Utc};
use ent_auth::Role;
use ent_types::materiel_resa::*;

fn bien(etiquette: &str) -> BienSaisie {
    BienSaisie {
        etiquette: etiquette.into(),
        categorie: "informatique".into(),
        libelle: "Chariot".into(),
        numero_serie: None,
        acquis_le: None,
        lieu_libelle: None,
    }
}

#[tokio::test]
async fn retrait_retour_conflit_remplacement_et_vehicule() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let prof2 = c.a(c.prof2, Role::Prof);
    let mut biens = Vec::new();
    for e in ["RES-1", "RES-2"] {
        let b = c.ent.materiel_bien_creer(&dir, bien(e)).await.unwrap();
        c.ent
            .materiel_bien_reservable(
                &dir,
                b.id,
                ReservableSaisie {
                    reservable: true,
                    version: 1,
                },
            )
            .await
            .unwrap();
        biens.push(b.id);
    }
    let h = |n: i64| Utc::now() + Duration::hours(n);
    let resa = |de: i64, a: i64| ReservationSaisie {
        bien_id: biens[0],
        debut: Some(h(de)),
        fin: Some(h(a)),
        debut_locale: None,
        fin_locale: None,
        intitule: "SVT".into(),
    };
    let proche = c
        .ent
        .materiel_reservation_creer(&prof, resa(1, 2))
        .await
        .unwrap();
    let loin = c
        .ent
        .materiel_reservation_creer(&prof, resa(48, 50))
        .await
        .unwrap();

    // Trop tôt, ou par un collègue : refusé.
    let vide = RetraitSaisieDto::default;
    assert!(c.ent.resa_retirer(&prof, loin.id, vide()).await.is_err());
    assert!(c.ent.resa_retirer(&prof2, proche.id, vide()).await.is_err());
    c.ent.resa_retirer(&prof, proche.id, vide()).await.unwrap();
    assert!(c.ent.resa_retirer(&prof, proche.id, vide()).await.is_err());

    // Un constat « abîmé » demande une observation.
    let rendu = |constat: &str| RenduSaisieDto {
        constat: constat.into(),
        ..Default::default()
    };
    assert!(c
        .ent
        .resa_rendre(&prof, proche.id, rendu("abime"))
        .await
        .is_err());
    c.ent
        .resa_rendre(&prof, proche.id, rendu("bon"))
        .await
        .unwrap();

    // Panne : la réservation à venir passe en conflit, puis se reporte sur l'autre chariot.
    c.ent
        .materiel_bien_etat(
            &dir,
            biens[0],
            EtatSaisie {
                etat: "en_reparation".into(),
                version: 2,
            },
        )
        .await
        .unwrap();
    let t = c.ent.resa_tableau(&prof).await.unwrap();
    let en_conflit = t.reservations.iter().find(|r| r.id == loin.id).unwrap();
    assert_eq!(en_conflit.conflit.as_deref(), Some("en_reparation"));
    let choix = c.ent.resa_remplacements(&prof, loin.id).await.unwrap();
    assert_eq!(choix.len(), 1);
    c.ent
        .resa_remplacer(&prof, loin.id, RemplacerDto { bien_id: biens[1] })
        .await
        .unwrap();
    let t = c.ent.resa_tableau(&prof).await.unwrap();
    assert!(t.reservations.iter().all(|r| r.conflit.is_none()));

    // CRM-17 : contrôle technique échu, réservation refusée.
    let hier = c
        .ent
        .jour_etablissement(c.etab)
        .await
        .unwrap()
        .pred_opt()
        .unwrap();
    c.ent
        .resa_vehicule(
            &dir,
            VehiculeSaisieDto {
                bien_id: biens[1],
                permis: "permis_b".into(),
                assurance_jusqu_au: None,
                controle_jusqu_au: Some(hier),
            },
        )
        .await
        .unwrap();
    let mut echu = resa(100, 101);
    echu.bien_id = biens[1];
    let e = c
        .ent
        .materiel_reservation_creer(&prof2, echu)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("contrôle technique"), "{e}");

    // CRM-18 : véhicule sans permis enregistré : refus.
    c.ent
        .resa_vehicule(
            &dir,
            VehiculeSaisieDto {
                bien_id: biens[1],
                permis: "permis_b".into(),
                assurance_jusqu_au: None,
                controle_jusqu_au: None,
            },
        )
        .await
        .unwrap();
    c.ent
        .resa_reglage(
            &dir,
            ReglageResaDto {
                retrait_avance_minutes: 1440,
                mise_en_place_jours: 1,
            },
        )
        .await
        .unwrap();
    let mut sans_permis = resa(100, 101);
    sans_permis.bien_id = biens[1];
    let e = c
        .ent
        .materiel_reservation_creer(&prof2, sans_permis)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("permis"), "{e}");
    let mut s = resa(3, 4);
    s.bien_id = biens[1];
    let v = c.ent.materiel_reservation_creer(&prof2, s).await;
    // Refusée dès la réservation une fois le contrôle raccordé, sinon au retrait.
    if let Ok(v) = v {
        let e = c
            .ent
            .resa_retirer(
                &prof2,
                v.id,
                RetraitSaisieDto {
                    etat_depart: None,
                    km_depart: Some(10),
                },
            )
            .await;
        assert!(e.is_err());
    }
}
