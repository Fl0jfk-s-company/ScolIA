//! Socle 8, lot N11 : réglage par l'établissement de la bascule vers la brique et de la désactivation des natures facultatives.
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::ntf::catalogue::{self, ABSENCE_CONSTATEE};
use crate::ntf::reglages_nature::facultative;
use crate::tests_notifications_n1::labo;

#[tokio::test]
async fn l6b_la_direction_bascule_une_nature_et_une_brique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let role = cast.direction.role.as_str();

    // Défaut : la vie scolaire passe par la brique, les autres briques restent sur l'ancien chemin.
    let avant = ent.ntf_natures_for_actor(etab, dir, role).await.unwrap();
    assert_eq!(avant.len(), catalogue::NATURES.len());
    let absence = avant.iter().find(|n| n.code == ABSENCE_CONSTATEE.code).unwrap();
    assert!(absence.via_brique && !absence.desactivee && !absence.facultative);
    assert!(avant.iter().filter(|n| n.brique != "vie_scolaire").all(|n| !n.via_brique));

    // La direction coupe (retour à l'ancien chemin), puis rebascule ; chaque état est relu.
    let v = ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(false), None)
        .await
        .unwrap();
    assert!(!v.via_brique);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert!(!crate::ntf::service::reglage_nature(&mut tx, etab, ABSENCE_CONSTATEE.code).await.unwrap().via_brique);
    drop(tx);
    let v = ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(true), None)
        .await
        .unwrap();
    assert!(v.via_brique && !v.desactivee);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let r = crate::ntf::service::reglage_nature(&mut tx, etab, ABSENCE_CONSTATEE.code).await.unwrap();
    assert!(r.via_brique);
    drop(tx);

    // Une nature à plancher ne se désactive jamais ; une nature inconnue est refusée.
    assert!(ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, None, Some(true))
        .await
        .is_err());
    assert!(ent.ntf_regler_nature_for_actor(etab, dir, role, "inconnue.nature", Some(true), None).await.is_err());

    // Une nature facultative se désactive, sans toucher à la bascule déjà posée.
    if let Some(f) = catalogue::NATURES.iter().find(|n| facultative(n)) {
        let v = ent.ntf_regler_nature_for_actor(etab, dir, role, f.code, None, Some(true)).await.unwrap();
        assert!(v.desactivee);
        ent.ntf_regler_nature_for_actor(etab, dir, role, f.code, None, Some(false)).await.unwrap();
    }

    // Bascule d'une brique entière, puis retour à l'ancien chemin.
    let touchees = ent.ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", true).await.unwrap();
    assert!(!touchees.is_empty() && touchees.iter().all(|n| n.via_brique && n.brique == "vie_scolaire"));
    let retour = ent.ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", false).await.unwrap();
    assert!(retour.iter().all(|n| !n.via_brique));
    ent.ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", true).await.unwrap();
    assert!(ent.ntf_basculer_brique_for_actor(etab, dir, role, "brique_inconnue", true).await.is_err());
}

#[tokio::test]
async fn l6b_seule_la_direction_regle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    for p in [&cast.prof, &cast.parent_lea, &cast.cpe] {
        let role = p.role.as_str();
        assert!(ent.ntf_natures_for_actor(etab, p.user_id, role).await.is_err(), "{role}");
        assert!(ent
            .ntf_regler_nature_for_actor(etab, p.user_id, role, ABSENCE_CONSTATEE.code, Some(true), None)
            .await
            .is_err());
    }
}
