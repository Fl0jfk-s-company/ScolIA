//! Messagerie, lot M10b (`docs/socles/16_MESSAGERIE.md` §14, MSG-224, MSG-225) : gel et levée du gel.

use super::tests_messagerie_m1::{ouvrir_un, role};
use super::*;
use ent_auth::Role;

#[tokio::test]
async fn m10b_gel_prioritaire_et_levee_par_la_direction() {
    let Some((ent, cast)) = super::tests_messagerie_m1::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, prof, lily, harry) =
        (cast.direction.user_id, cast.cpe.user_id, cast.prof.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Gel").await;
    // Refus : professeur, parent, motif libre.
    assert!(ent.geler_fil_for_actor(etab, prof, role(Role::Prof), o.fil.id, "harcelement").await.is_err());
    assert!(ent.geler_fil_for_actor(etab, lily, role(Role::Parent), o.fil.id, "harcelement").await.is_err());
    assert!(ent.geler_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, "il m'a insulté").await.is_err());
    // La CPE, participante, gèle ; un second gel ne change rien.
    assert!(ent.geler_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, "harcelement").await.unwrap());
    assert!(!ent.geler_fil_for_actor(etab, dir, role(Role::Direction), o.fil.id, "procedure").await.unwrap());
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1").bind(o.fil.id).fetch_one(ent.pool()).await.unwrap();
    assert_eq!(etat, "gele");
    // Un fil gelé n'est ni redistribué-clos ni clos au départ de l'élève ; la CPE ne lève pas.
    ent.clore_fils_eleve_sorti_for_actor(etab, dir, role(Role::Direction), harry).await.unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1").bind(o.fil.id).fetch_one(ent.pool()).await.unwrap();
    assert_eq!(etat, "gele");
    assert!(ent.lever_gel_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, "erreur").await.is_err());
    assert!(ent.lever_gel_fil_for_actor(etab, dir, role(Role::Direction), o.fil.id, "pas un code").await.is_err());
    assert!(ent.lever_gel_fil_for_actor(etab, dir, role(Role::Direction), o.fil.id, "procedure_close").await.unwrap());
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1").bind(o.fil.id).fetch_one(ent.pool()).await.unwrap();
    assert_eq!(etat, "ouvert", "l'état d'avant est rendu");
    assert!(!ent.lever_gel_fil_for_actor(etab, dir, role(Role::Direction), o.fil.id, "procedure_close").await.unwrap());
    // L'historique reste : un gel levé, aucun gel vivant.
    let (tot, vivants): (i64, i64) = sqlx::query_as("SELECT count(*), count(*) FILTER (WHERE leve_le IS NULL) FROM ent_msg_gel WHERE fil_id = $1")
        .bind(o.fil.id).fetch_one(ent.pool()).await.unwrap();
    assert_eq!((tot, vivants), (1, 0));
}
