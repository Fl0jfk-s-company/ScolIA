//! Messagerie, lot M10c (`docs/socles/16_MESSAGERIE.md` §14, MSG-220, MSG-222) : signalements.

use super::tests_messagerie_m1::{ouvrir_un, role};
use ent_auth::Role;

#[tokio::test]
async fn m10c_signalement_gel_rappel_et_traitement() {
    let Some((ent, cast)) = super::tests_messagerie_m1::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, lily, tom, harry) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
        cast.eleve_lea_id,
    );
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Signalement").await;
    // Un parent étranger au fil ne signale pas (404 uniforme) ; un motif libre est refusé.
    assert!(ent
        .signaler_for_actor(etab, tom, role(Role::Parent), o.fil.id, None, "injure")
        .await
        .is_err());
    assert!(ent
        .signaler_for_actor(
            etab,
            lily,
            role(Role::Parent),
            o.fil.id,
            None,
            "il m'a dit des choses"
        )
        .await
        .is_err());
    // Un message d'un autre fil n'est pas signalable ici.
    assert!(ent
        .signaler_for_actor(
            etab,
            lily,
            role(Role::Parent),
            o.fil.id,
            Some(uuid::Uuid::new_v4()),
            "injure"
        )
        .await
        .is_err());
    // Injure : pas de gel, pas de rappel, sans doublon.
    let a = ent
        .signaler_for_actor(etab, lily, role(Role::Parent), o.fil.id, None, "injure")
        .await
        .unwrap();
    let a2 = ent
        .signaler_for_actor(etab, lily, role(Role::Parent), o.fil.id, None, "injure")
        .await
        .unwrap();
    assert!(!a.fil_gele && a.rappel.is_none());
    assert_eq!(a.signalement_id, a2.signalement_id);
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1")
        .bind(o.fil.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "ouvert");
    // Harcèlement : gel immédiat et rappel du 3018.
    let h = ent
        .signaler_for_actor(
            etab,
            lily,
            role(Role::Parent),
            o.fil.id,
            None,
            "harcelement",
        )
        .await
        .unwrap();
    assert!(h.fil_gele);
    assert_eq!(h.rappel, Some("3018"));
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_msg_fil WHERE id = $1")
        .bind(o.fil.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "gele");
    // Liste et traitement : direction seulement.
    assert!(ent
        .signalements_ouverts_for_actor(etab, cpe, role(Role::Cpe))
        .await
        .is_err());
    let l = ent
        .signalements_ouverts_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    assert!(l.iter().any(|s| s.id == h.signalement_id));
    assert!(ent
        .traiter_signalement_for_actor(etab, cpe, role(Role::Cpe), a.signalement_id, "classe")
        .await
        .is_err());
    assert!(ent
        .traiter_signalement_for_actor(
            etab,
            dir,
            role(Role::Direction),
            a.signalement_id,
            "supprime"
        )
        .await
        .is_err());
    ent.traiter_signalement_for_actor(etab, dir, role(Role::Direction), a.signalement_id, "classe")
        .await
        .unwrap();
    // Un signalement traité ne se retraite pas ; le gel reste (levée par la direction seulement).
    assert!(ent
        .traiter_signalement_for_actor(etab, dir, role(Role::Direction), a.signalement_id, "classe")
        .await
        .is_err());
    let l = ent
        .signalements_ouverts_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    assert!(l.iter().all(|s| s.id != a.signalement_id));
}
