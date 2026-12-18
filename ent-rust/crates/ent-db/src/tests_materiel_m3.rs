//! Socle 44, lot M3 (migration 4401) : réservation de matériel mobile et prêt à une classe.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_m1::{BienSaisie, PretSaisie};
use crate::materiel_m3::{ReservableSaisie, ReservationSaisie};
use crate::tests_voyages_v0d::cadre;
use chrono::{Duration, Utc};
use ent_auth::Role;

fn chariot(etiquette: &str) -> BienSaisie {
    BienSaisie {
        etiquette: etiquette.into(),
        categorie: "informatique".into(),
        libelle: "Chariot de 15 tablettes".into(),
        numero_serie: None,
        acquis_le: None,
        lieu_libelle: Some("Salle info".into()),
    }
}

#[tokio::test]
async fn reservation_d_un_chariot_sans_double_reservation() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let prof2 = c.a(c.prof2, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);

    let b = c
        .ent
        .materiel_bien_creer(&dir, chariot("CHA-001"))
        .await
        .unwrap();
    let h = |n: i64| Utc::now() + Duration::hours(n);
    let saisie = |debut, fin| ReservationSaisie {
        bien_id: b.id,
        debut: Some(debut),
        fin: Some(fin),
        debut_locale: None,
        fin_locale: None,
        intitule: "Cours de SVT".into(),
    };

    // Un bien non marqué ne se réserve pas ; seul un gestionnaire le marque ; un parent ne voit rien.
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(1), h(3)))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_bien_reservable(
            &prof,
            b.id,
            ReservableSaisie {
                reservable: true,
                version: 1
            }
        )
        .await
        .is_err());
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
    assert!(c.ent.materiel_reservables(&parent).await.is_err());
    assert_eq!(c.ent.materiel_reservables(&prof).await.unwrap().len(), 1);

    // Plages invalides : passé, fin avant début, plus de 14 jours.
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(-5), h(-3)))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(3), h(1)))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(1), h(1) + Duration::days(15)))
        .await
        .is_err());

    // Réservation confirmée ; le chevauchement est refusé, la plage contiguë passe.
    let r = c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(1), h(3)))
        .await
        .unwrap();
    assert!(r.mienne && r.statut == "confirmee");
    assert!(c
        .ent
        .materiel_reservation_creer(&prof2, saisie(h(2), h(4)))
        .await
        .is_err());
    let suivante = c
        .ent
        .materiel_reservation_creer(&prof2, saisie(h(3), h(4)))
        .await
        .unwrap();
    // Planning : tout le personnel voit les plages, jamais le nom ; `mienne` distingue.
    let plan = c
        .ent
        .materiel_reservations(&prof2, Some(b.id), false)
        .await
        .unwrap();
    assert_eq!(plan.len(), 2);
    assert_eq!(plan.iter().filter(|p| p.mienne).count(), 1);
    assert_eq!(
        c.ent
            .materiel_reservations(&prof2, None, true)
            .await
            .unwrap()
            .len(),
        1
    );

    // On ne démarque pas un bien qui a des réservations à venir.
    assert!(c
        .ent
        .materiel_bien_reservable(
            &dir,
            b.id,
            ReservableSaisie {
                reservable: false,
                version: 2
            }
        )
        .await
        .is_err());

    // Annulation : pas celle d'un collègue ; la sienne, ou n'importe laquelle pour la direction.
    assert!(c
        .ent
        .materiel_reservation_annuler(&prof2, r.id)
        .await
        .is_err());
    let a = c
        .ent
        .materiel_reservation_annuler(&prof, r.id)
        .await
        .unwrap();
    assert_eq!(a.statut, "annulee");
    assert!(c
        .ent
        .materiel_reservation_annuler(&prof, r.id)
        .await
        .is_err());
    // La plage libérée se réserve de nouveau.
    c.ent
        .materiel_reservation_creer(&prof2, saisie(h(1), h(2)))
        .await
        .unwrap();
    c.ent
        .materiel_reservation_annuler(&dir, suivante.id)
        .await
        .unwrap();

    // Heures murales de l'établissement (formulaire web) : acceptées ; mélange des deux formes refusé.
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap() + Duration::days(10);
    let neuf = jour.and_hms_opt(9, 0, 0).unwrap();
    let onze = jour.and_hms_opt(11, 0, 0).unwrap();
    let locale = ReservationSaisie {
        bien_id: b.id,
        debut: None,
        fin: None,
        debut_locale: Some(neuf),
        fin_locale: Some(onze),
        intitule: "TP".into(),
    };
    c.ent
        .materiel_reservation_creer(&prof, locale.clone())
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_reservation_creer(&prof2, locale.clone())
        .await
        .is_err());
    let melange = ReservationSaisie {
        debut: Some(h(20)),
        ..locale
    };
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, melange)
        .await
        .is_err());

    // Un bien hors service ne se réserve plus.
    c.ent
        .materiel_bien_etat(
            &dir,
            b.id,
            crate::materiel_m1::EtatSaisie {
                etat: "en_reparation".into(),
                version: 2,
            },
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_reservation_creer(&prof, saisie(h(10), h(11)))
        .await
        .is_err());
}

#[tokio::test]
async fn pret_a_une_classe_avec_responsable_nomme() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let prof2 = c.a(c.prof2, Role::Prof);

    let b = c
        .ent
        .materiel_bien_creer(&dir, chariot("CHA-002"))
        .await
        .unwrap();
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
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let saisie = |classe, responsable, eleve| PretSaisie {
        bien_id: b.id,
        eleve_id: eleve,
        user_id: None,
        classe_id: classe,
        responsable_user_id: responsable,
        retour_prevu: jour + Duration::days(5),
        etat_depart: None,
    };
    // Une classe exige un responsable ; un responsable sans classe est refusé ; jamais classe + élève.
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(Some(c.classe), None, None))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(None, Some(c.prof), None))
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_preter(
            &dir,
            saisie(Some(c.classe), Some(c.prof), Some(c.eleves[0]))
        )
        .await
        .is_err());
    // Classe inconnue : introuvable.
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(Some(uuid::Uuid::new_v4()), Some(c.prof), None))
        .await
        .is_err());
    let p = c
        .ent
        .materiel_preter(&dir, saisie(Some(c.classe), Some(c.prof), None))
        .await
        .unwrap();
    assert_eq!(p.classe_id, Some(c.classe));
    assert_eq!(p.responsable_user_id, Some(c.prof));
    // Le responsable voit le prêt dans « mon matériel » ; un autre agent non.
    assert_eq!(c.ent.materiel_mes_prets(&prof).await.unwrap().len(), 1);
    assert!(c.ent.materiel_mes_prets(&prof2).await.unwrap().is_empty());
    // Un seul prêt ouvert par bien, tous genres confondus.
    assert!(c
        .ent
        .materiel_preter(&dir, saisie(None, None, Some(c.eleves[0])))
        .await
        .is_err());
    // Prêté, le chariot ne se réserve pas sur la période du prêt.
    let h = |n: i64| Utc::now() + Duration::hours(n);
    assert!(c
        .ent
        .materiel_reservation_creer(
            &prof2,
            ReservationSaisie {
                bien_id: b.id,
                debut: Some(h(1)),
                fin: Some(h(2)),
                debut_locale: None,
                fin_locale: None,
                intitule: "SVT".into()
            }
        )
        .await
        .is_err());
    c.ent
        .materiel_retour(
            &dir,
            p.id,
            crate::materiel_m1::RetourSaisie { etat_retour: None },
        )
        .await
        .unwrap();
    c.ent
        .materiel_reservation_creer(
            &prof2,
            ReservationSaisie {
                bien_id: b.id,
                debut: Some(h(1)),
                fin: Some(h(2)),
                debut_locale: None,
                fin_locale: None,
                intitule: "SVT".into(),
            },
        )
        .await
        .unwrap();
}
