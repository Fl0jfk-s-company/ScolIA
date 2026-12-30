//! Socle 37 orientation, lot OR0 : vœux d'orientation fermés à la famille et à l'élève (OD1), écriture, journal et événement
//! dans une seule transaction (OD2), éprouvés contre PostgreSQL.

use super::tests_sante_s3::labo;
use crate::service::{EntDbError, RefusMetier};
use domain_eleve::{CreerFiliere, PoserVoeu};

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _)))
}

#[tokio::test]
async fn or0_voeux_fermes_a_la_famille_journal_et_evenement_atomiques() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = cast.administratif.user_id;
    let pool = ent.pool_verif();
    let code = format!("OR0{}", &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let f = ent
        .creer_filiere_for_actor(
            "administratif",
            CreerFiliere {
                etablissement_id: etab,
                code,
                libelle: "Filière OR0".into(),
                mef: None,
                actor_user_id: adm,
            },
        )
        .await
        .unwrap();
    let annee = "2026-2027".to_string();
    let cmd = |actor, rang| PoserVoeu {
        etablissement_id: etab,
        eleve_id: cast.eleve_lea_id,
        filiere_id: f.id,
        rang,
        annee_scolaire: annee.clone(),
        actor_user_id: actor,
    };

    // OD1 : le parent lié et l'élève ne posent plus de vœu ; un refus explicite, rien n'est écrit.
    for (u, r) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.parent_tom.user_id, "eleve"),
    ] {
        let e = ent.poser_voeu_for_actor(r, cmd(u, 1)).await.unwrap_err();
        assert!(
            matches!(e, EntDbError::Refus(RefusMetier::Interdit, m) if m.contains("fiche de dialogue")),
            "{r} : {e:?}"
        );
    }
    assert!(interdit(
        ent.poser_voeu_for_actor("parent", cmd(cast.parent_lea.user_id, 2))
            .await
    ));
    let n0: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_voeu_inscription WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3")
        .bind(etab).bind(cast.eleve_lea_id).bind(&annee).fetch_one(pool).await.unwrap();
    assert_eq!(n0, 0, "aucun vœu écrit par la famille");

    // Le personnel garde l'écriture : vœu, journal et événement partent ensemble.
    let ev0: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = 'ins.voeu'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    let v = ent
        .poser_voeu_for_actor("administratif", cmd(adm, 1))
        .await
        .unwrap();
    let ev1: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = 'ins.voeu'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ev1, ev0 + 1, "événement publié dans la transaction");
    let j: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND eleve_id = $2 AND domaine = 'voeux' AND action = 'voeu_pose' AND actor_user_id = $3")
        .bind(etab).bind(cast.eleve_lea_id).bind(adm).fetch_one(pool).await.unwrap();
    assert_eq!(j, 1);

    // Retrait : refusé à la famille, journalisé pour le personnel, introuvable la seconde fois.
    assert!(interdit(
        ent.retirer_voeu_for_actor(
            "parent",
            etab,
            cast.parent_lea.user_id,
            cast.eleve_lea_id,
            v.id
        )
        .await
    ));
    ent.retirer_voeu_for_actor("administratif", etab, adm, cast.eleve_lea_id, v.id)
        .await
        .unwrap();
    let j2: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND eleve_id = $2 AND domaine = 'voeux' AND action = 'voeu_retire'")
        .bind(etab).bind(cast.eleve_lea_id).fetch_one(pool).await.unwrap();
    assert_eq!(j2, 1);
    assert!(ent
        .retirer_voeu_for_actor("administratif", etab, adm, cast.eleve_lea_id, v.id)
        .await
        .is_err());
    let n1: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_voeu_inscription WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3")
        .bind(etab).bind(cast.eleve_lea_id).bind(&annee).fetch_one(pool).await.unwrap();
    assert_eq!(n1, 0);
}
