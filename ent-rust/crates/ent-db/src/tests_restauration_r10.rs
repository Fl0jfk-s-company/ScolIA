//! Socle 40, lot R10 : QR du jour, geste daté, liste de secours et cartes d'une classe (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use chrono::{Duration, Utc};
use domain_eleve::RepasActiviteKind;
use ent_auth::Role;

#[tokio::test]
async fn reglage_liste_et_geste_du_self() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_tom_id);
    let (role, user) = (Role::Direction.as_str(), cast.direction.user_id);
    let famille = Role::Parent.as_str();

    // Ni la liste, ni un geste, ni les cartes pour une famille ; pas de QR pour le personnel.
    assert!(matches!(
        ent.repas_liste_self_for_actor(etab, famille, cast.parent_tom.user_id, Utc::now())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cartes_lot_for_actor(etab, famille, cast.parent_tom.user_id, "4B", false)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.repas_qr_for_actor(etab, role, user, Utc::now()).await,
        Err(EntDbError::Forbidden)
    ));

    // L'établissement peut refuser la liste sur les téléphones.
    let mut r = ent
        .repas_reglage_mobile_for_actor(etab, role)
        .await
        .unwrap();
    r.hors_ligne_actif = false;
    ent.repas_reglage_mobile_poser_for_actor(etab, role, user, r)
        .await
        .unwrap();
    assert!(matches!(
        ent.repas_liste_self_for_actor(etab, role, user, Utc::now())
            .await,
        Err(EntDbError::Refus(RefusMetier::Interdit, _))
    ));
    r.hors_ligne_actif = true;
    ent.repas_reglage_mobile_poser_for_actor(etab, role, user, r)
        .await
        .unwrap();
    let liste = ent
        .repas_liste_self_for_actor(etab, role, user, Utc::now())
        .await
        .unwrap();
    assert!(liste.expire_le > Utc::now());
    assert!(liste.expire_le <= Utc::now() + Duration::hours(26));

    // Un geste trop vieux ou daté du futur est refusé avant toute écriture.
    for geste in [
        Utc::now() - Duration::hours(72),
        Utc::now() + Duration::hours(1),
    ] {
        assert!(matches!(
            ent.self_geste_for_actor(
                etab,
                role,
                user,
                None,
                Some(eleve),
                RepasActiviteKind::Midi,
                geste,
                Utc::now()
            )
            .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    // Un QR faux ne désigne personne.
    let faux = format!("SR1.{}.0000000000000000", eleve.simple());
    assert!(ent
        .self_geste_for_actor(
            etab,
            role,
            user,
            Some(&faux),
            None,
            RepasActiviteKind::Midi,
            Utc::now(),
            Utc::now()
        )
        .await
        .is_err());
}
