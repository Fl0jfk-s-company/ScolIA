//! Compléments de la messagerie (`msg_suite_a.rs`) : confidentialité, clôture, relance unique, redirection.

use super::tests_messagerie_m1::{ecrit, labo, lit, ouvrir_un, role};
use ent_auth::Role;

/// Retire la plage calme des messages du fil : l'essai ne dépend pas de l'heure.
async fn remettre(ent: &crate::service::PgEnt, fil: uuid::Uuid) {
    sqlx::query("UPDATE ent_msg SET remise_prevue_le = NULL WHERE fil_id = $1")
        .bind(fil)
        .execute(ent.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn suite_a_fil_confidentiel_reserve_aux_participants() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, lily) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let o = ouvrir_un(
        &ent,
        etab,
        Role::Cpe,
        cpe,
        cast.eleve_lea_id,
        "Situation délicate",
    )
    .await;
    remettre(&ent, o.fil.id).await;
    // Témoin : le secrétariat, non membre, lit avant ; un parent ne marque rien.
    let adm = cast.administratif.user_id;
    assert!(lit(&ent, etab, adm, Role::Administratif, o.fil.id).await);
    assert!(ent
        .marquer_fil_sensible_for_actor(etab, lily, role(Role::Parent), o.fil.id, true)
        .await
        .is_err());
    ent.marquer_fil_sensible_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, true)
        .await
        .unwrap();
    assert!(!lit(&ent, etab, adm, Role::Administratif, o.fil.id).await);
    assert!(!lit(&ent, etab, dir, Role::Direction, o.fil.id).await);
    assert!(lit(&ent, etab, cpe, Role::Cpe, o.fil.id).await);
    assert!(lit(&ent, etab, lily, Role::Parent, o.fil.id).await);
}

#[tokio::test]
async fn suite_a_relance_unique_et_cloture_apres_reponse() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily) = (cast.cpe.user_id, cast.parent_lea.user_id);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, cast.eleve_lea_id, "Réunion").await;
    remettre(&ent, o.fil.id).await;
    // La famille ne relance pas ; le personnel relance une seule fois.
    assert!(ent
        .relancer_fil_for_actor(etab, lily, role(Role::Parent), o.fil.id)
        .await
        .is_err());
    assert!(
        ent.relancer_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
            .await
            .unwrap()
            >= 1
    );
    assert!(ent
        .relancer_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
        .await
        .is_err());
    // Une question de la famille sans réponse interdit la clôture (R-M45), « c'est réglé » la lève.
    assert!(ecrit(&ent, etab, lily, Role::Parent, o.fil.id, "Une question").await);
    remettre(&ent, o.fil.id).await;
    assert!(ent
        .clore_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
        .await
        .is_err());
    assert!(ent
        .dire_regle_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
        .await
        .is_err());
    assert!(ecrit(&ent, etab, cpe, Role::Cpe, o.fil.id, "Voici la réponse").await);
    remettre(&ent, o.fil.id).await;
    ent.clore_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
        .await
        .unwrap();
    assert!(!ecrit(&ent, etab, lily, Role::Parent, o.fil.id, "Encore").await);
}

#[tokio::test]
async fn suite_a_redirection_refuse_une_famille_et_soi_meme() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily) = (cast.cpe.user_id, cast.parent_lea.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    for user in [lily, cpe] {
        let (personne,): (uuid::Uuid,) =
            sqlx::query_as("SELECT ent_msg_personne_du_compte($1, $2)")
                .bind(etab)
                .bind(user)
                .fetch_one(ent.pool())
                .await
                .unwrap();
        assert!(ent
            .poser_redirection_for_actor(
                etab,
                cpe,
                role(Role::Cpe),
                jour,
                jour,
                Some(personne),
                None
            )
            .await
            .is_err());
    }
}
