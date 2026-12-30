//! Socle 8, lot N11 : réglage par l'établissement de la bascule vers la brique et de la désactivation des natures facultatives.
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use crate::ntf::catalogue::{self, ABSENCE_CONSTATEE};
use crate::ntf::reglages_nature::facultative;
use crate::tests_notifications_n1::{
    absence_appel, avis_de, distribuer, evenement, labo, notifications_legacy, publier,
};
use ent_events::{types, AggregateKind};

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
    let absence = avant
        .iter()
        .find(|n| n.code == ABSENCE_CONSTATEE.code)
        .unwrap();
    assert!(absence.via_brique && !absence.desactivee && !absence.facultative);
    assert!(avant
        .iter()
        .filter(|n| n.brique != "vie_scolaire"
            && !catalogue::SANS_ANCIEN_CHEMIN.contains(&n.code.as_str()))
        .all(|n| !n.via_brique));
    // Natures sans ancien circuit : la brique est seule, sans bascule proposée.
    assert!(avant
        .iter()
        .filter(|n| catalogue::SANS_ANCIEN_CHEMIN.contains(&n.code.as_str()))
        .all(|n| n.via_brique && !n.bascule_possible));

    // La direction coupe (retour à l'ancien chemin), puis rebascule ; chaque état est relu.
    let v = ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(false), None)
        .await
        .unwrap();
    assert!(!v.via_brique);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    assert!(
        !crate::ntf::service::reglage_nature(&mut tx, etab, ABSENCE_CONSTATEE.code)
            .await
            .unwrap()
            .via_brique
    );
    drop(tx);
    let v = ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(true), None)
        .await
        .unwrap();
    assert!(v.via_brique && !v.desactivee);
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let r = crate::ntf::service::reglage_nature(&mut tx, etab, ABSENCE_CONSTATEE.code)
        .await
        .unwrap();
    assert!(r.via_brique);
    drop(tx);

    // Une nature à plancher ne se désactive jamais ; une nature inconnue est refusée.
    assert!(ent
        .ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, None, Some(true))
        .await
        .is_err());
    assert!(ent
        .ntf_regler_nature_for_actor(etab, dir, role, "inconnue.nature", Some(true), None)
        .await
        .is_err());

    // Une nature facultative se désactive, sans toucher à la bascule déjà posée.
    if let Some(f) = catalogue::NATURES.iter().find(|n| facultative(n)) {
        let v = ent
            .ntf_regler_nature_for_actor(etab, dir, role, f.code, None, Some(true))
            .await
            .unwrap();
        assert!(v.desactivee);
        ent.ntf_regler_nature_for_actor(etab, dir, role, f.code, None, Some(false))
            .await
            .unwrap();
    }

    // Bascule d'une brique entière, puis retour à l'ancien chemin.
    let touchees = ent
        .ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", true)
        .await
        .unwrap();
    assert!(
        !touchees.is_empty()
            && touchees
                .iter()
                .all(|n| n.via_brique && n.brique == "vie_scolaire")
    );
    let retour = ent
        .ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", false)
        .await
        .unwrap();
    assert!(retour.iter().all(|n| !n.via_brique));
    ent.ntf_basculer_brique_for_actor(etab, dir, role, "vie_scolaire", true)
        .await
        .unwrap();
    assert!(ent
        .ntf_basculer_brique_for_actor(etab, dir, role, "brique_inconnue", true)
        .await
        .is_err());
}

#[tokio::test]
async fn l6b_seule_la_direction_regle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    for p in [&cast.prof, &cast.parent_lea, &cast.cpe] {
        let role = p.role.as_str();
        assert!(
            ent.ntf_natures_for_actor(etab, p.user_id, role)
                .await
                .is_err(),
            "{role}"
        );
        assert!(ent
            .ntf_regler_nature_for_actor(
                etab,
                p.user_id,
                role,
                ABSENCE_CONSTATEE.code,
                Some(true),
                None
            )
            .await
            .is_err());
    }
}

/// Sans aucun réglage, une absence prévient par la brique seule ; coupée, par l'ancien chemin seul : jamais les deux.
#[tokio::test]
async fn l6b_par_defaut_un_seul_chemin_previent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    let (dir, role) = (cast.direction.user_id, cast.direction.role.as_str());
    let evt = publier(&ent, absence_appel(etab, eleve)).await;
    distribuer(&ent, etab).await;
    assert_eq!(
        avis_de(&ent, etab, evt.id).await.len(),
        1,
        "la brique prévient"
    );
    assert_eq!(
        notifications_legacy(&ent, etab, parent, "absence_constatee").await,
        0,
        "l'ancien chemin se tait"
    );

    ent.ntf_regler_nature_for_actor(etab, dir, role, ABSENCE_CONSTATEE.code, Some(false), None)
        .await
        .unwrap();
    let evt = publier(&ent, absence_appel(etab, eleve)).await;
    distribuer(&ent, etab).await;
    assert!(
        avis_de(&ent, etab, evt.id).await.is_empty(),
        "la brique se tait"
    );
    assert_eq!(
        notifications_legacy(&ent, etab, parent, "absence_constatee").await,
        1,
        "l'ancien chemin prévient"
    );
}

/// Taire une nature facultative jamais réglée garde le chemin par défaut et n'envoie rien, par aucun des deux chemins.
#[tokio::test]
async fn l6b_une_nature_tue_ne_part_par_aucun_chemin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve, parent) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
    );
    let (dir, role) = (cast.direction.user_id, cast.direction.role.as_str());
    let code = catalogue::RETARD_CONSTATE.code;
    let retard = || {
        evenement(
            etab,
            types::RETARD_DECLARE,
            AggregateKind::Retard,
            eleve,
            serde_json::json!({"jour": "2026-11-05"}),
        )
    };
    let v = ent
        .ntf_regler_nature_for_actor(etab, dir, role, code, None, Some(true))
        .await
        .unwrap();
    assert!(
        v.desactivee && v.via_brique,
        "le chemin par défaut est conservé"
    );
    for via in [true, false] {
        ent.ntf_regler_nature_for_actor(etab, dir, role, code, Some(via), None)
            .await
            .unwrap();
        let evt = publier(&ent, retard()).await;
        distribuer(&ent, etab).await;
        assert!(avis_de(&ent, etab, evt.id).await.is_empty());
        assert_eq!(
            notifications_legacy(&ent, etab, parent, "retard").await,
            0,
            "via_brique={via}"
        );
    }
}
