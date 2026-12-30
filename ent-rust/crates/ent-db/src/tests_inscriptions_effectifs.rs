//! I12 : la requête des prévisions s'exécute, l'instantané se prend, un parent est refusé.

use super::*;
use crate::tests_evaluations::labo;
use ent_auth::Role;
use ent_types::inscriptions_effectifs::EffectifsDemande;

#[tokio::test]
async fn previsions_et_instantane_reserves_au_personnel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let demande = EffectifsDemande {
        annee_cible: "2027-2028".into(),
        taux_reinscription: Some(90),
        taux_desistement: None,
    };
    let dir = cast.direction.user_id;
    let d = ent
        .prendre_instantane_effectifs_for_actor(etab, dir, Role::Direction.as_str(), &demande)
        .await
        .unwrap();
    assert!(d
        .lignes
        .iter()
        .all(|l| l.prevision <= l.attendus + l.admis_a_confirmer + l.admis_confirmes));
    assert!(matches!(
        ent.effectifs_previsionnels_for_actor(
            etab,
            cast.parent_lea.user_id,
            Role::Parent.as_str(),
            &demande
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}
