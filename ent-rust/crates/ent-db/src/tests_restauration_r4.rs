//! Socle 40, lot R4 : calendrier famille et réservations, contre la base locale (feature `labo`). Sans
//! `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use domain_eleve::{FormuleCode, RepasActiviteKind};
use uuid::Uuid;

fn lundi_futur() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() + Duration::days(35);
    while j.weekday() != Weekday::Mon {
        j += Duration::days(1);
    }
    j
}

/// Midi (heure d'hiver ou d'été : avant 18 h à Paris) du jour donné.
fn midi(j: NaiveDate) -> chrono::DateTime<Utc> {
    Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap())
}

/// Un service neuf avec la formule « réservation » ouverte à tous, limite la veille à 18 h.
async fn service_a_la_reservation(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind)
         VALUES ($1, $2, $3, 'Service R4', 'soir')",
    )
    .bind(id)
    .bind(etab)
    .bind(format!("r4-{id}"))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.formule_poser_for_actor(
        etab,
        "direction",
        FormuleSaisie {
            activite_id: id,
            code: FormuleCode::Reservation,
            ouverte_dp: true,
            ouverte_internes: true,
            ouverte_externes: true,
            ouverte_commensaux: false,
            heure_limite_reservation: None,
            veille: true,
            heure_limite_annulation: None,
            annulation_forfait_permise: true,
        },
    )
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn la_famille_reserve_annule_et_la_cuisine_le_compte() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let parent = cast.parent_lea.user_id;
    let act = service_a_la_reservation(&ent, etab).await;
    let (lundi, mardi) = (lundi_futur(), lundi_futur() + Duration::days(1));
    let avant = midi(lundi - Duration::days(7));
    let base = &ent;
    let cal = |maintenant| async move {
        let ent = base;
        ent.repas_calendrier_for_actor(etab, parent, "parent", lea, lundi, mardi, maintenant)
            .await
            .unwrap()
            .into_iter()
            .filter(|l| l.activite_id == act)
            .collect::<Vec<_>>()
    };

    let c = cal(avant).await;
    assert_eq!(c.len(), 2);
    assert!(
        c.iter()
            .all(|l| l.peut_reserver && l.reservation_id.is_none()),
        "{c:?}"
    );

    let r = ent
        .repas_reserver_for_actor(etab, parent, "parent", lea, act, &[lundi, mardi], avant)
        .await
        .unwrap();
    assert!(r.iter().all(|x| x.reservee), "{r:?}");
    let encore = ent
        .repas_reserver_for_actor(etab, parent, "parent", lea, act, &[lundi], avant)
        .await
        .unwrap();
    assert!(!encore[0].reservee);
    let c = cal(avant).await;
    assert!(
        c.iter()
            .all(|l| l.statut == "du" && l.reservation_id.is_some() && l.peut_annuler_reservation),
        "{c:?}"
    );

    // La cuisine compte les deux repas réservés.
    let volumes = ent
        .volumes_repas_periode(domain_eleve::ExporterVolumesRepas {
            etablissement_id: etab,
            debut: lundi,
            fin: mardi,
            kind: Some(RepasActiviteKind::Soir),
        })
        .await
        .unwrap();
    let prevus: Vec<u32> = volumes
        .iter()
        .filter(|v| v.activite_id == act)
        .map(|v| v.nb_prevus)
        .collect();
    assert_eq!(prevus, vec![1, 1]);

    // Le dimanche à midi, lundi se réserve encore ; le lundi matin, il est trop tard.
    let id_lundi = c[0].reservation_id.unwrap();
    let trop_tard = midi(lundi);
    assert!(ent
        .repas_reservation_annuler_for_actor(etab, parent, "parent", lea, id_lundi, trop_tard)
        .await
        .is_err());
    ent.repas_reservation_annuler_for_actor(etab, parent, "parent", lea, id_lundi, avant)
        .await
        .unwrap();
    let c = cal(avant).await;
    assert!(c[0].reservation_id.is_none() && c[0].peut_reserver);
    assert!(c[1].reservation_id.is_some());

    // Une autre famille ne voit rien et ne réserve rien.
    let autre = cast.parent_tom.user_id;
    assert!(matches!(
        ent.repas_calendrier_for_actor(etab, autre, "parent", lea, lundi, mardi, avant)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.repas_reserver_for_actor(etab, autre, "parent", lea, act, &[lundi], avant)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // La trace d'une annulation ne s'efface pas.
    assert!(
        sqlx::query("DELETE FROM ent_repas_reservation WHERE id = $1")
            .bind(id_lundi)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}
