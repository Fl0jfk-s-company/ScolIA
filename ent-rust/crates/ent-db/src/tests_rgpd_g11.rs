//! Socle 27, palier G11 : implémentation réelle des ports de sortie (suspension du compte, diffusions).

use super::*;
use crate::conservation_ports_ent::{diffusions_coupees, PortsSortieEnt};
use crate::conservation_sortie::{DatesFermeture, PortsSortie};
use chrono::NaiveDate;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_brain_p0();
        })
        .await,
    )
}

async fn compte_present(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> bool {
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    n == 1
}

#[tokio::test]
async fn g11_suspension_reversible_du_compte_et_des_diffusions() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    let user = cast.prof.user_id;
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND (eleve_id = $2 OR user_id = $3)")
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let p = PortsSortieEnt::new(ent.pool().clone());

    assert!(!diffusions_coupees(ent.pool(), etab, eleve).await.unwrap());
    // Idempotent : deux fois de suite, même résultat.
    for _ in 0..2 {
        p.couper_diffusions(etab, eleve).await.unwrap();
        p.desactiver_compte(etab, eleve).await.unwrap();
    }
    assert!(diffusions_coupees(ent.pool(), etab, eleve).await.unwrap());
    assert!(!compte_present(&ent, etab, eleve).await, "compte suspendu");

    for _ in 0..2 {
        p.reactiver_compte(etab, eleve).await.unwrap();
    }
    assert!(compte_present(&ent, etab, eleve).await, "compte rétabli");
    assert!(!diffusions_coupees(ent.pool(), etab, eleve).await.unwrap());

    // G12 : l'avis de fermeture est réellement créé, une seule fois par date annoncée.
    let dates = DatesFermeture {
        eleve: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        famille: NaiveDate::from_ymd_opt(2027, 2, 1),
    };
    for _ in 0..2 {
        p.prevenir_famille(etab, eleve, dates).await.unwrap();
    }
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification
          WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'sortie_acces' AND destinataire_user_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1, "un seul avis à l'élève");
}
