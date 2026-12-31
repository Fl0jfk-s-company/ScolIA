//! ADM-04 : après un décès, aucun message ne part et les liens sont clos (base locale, `labo`).

use super::*;
use crate::tests_evaluations::labo;
use ent_auth::Role;

#[tokio::test]
async fn deces_d_un_responsable_coupe_les_envois_et_clot_les_liens() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (eleve, parent) = (cast.eleve_lea_id, cast.parent_lea.user_id);
    let personne: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(parent)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let hier = domain_eleve::today_utc() - chrono::Duration::days(1);
    assert!(matches!(
        ent.declarer_deces_personne_for_actor(
            etab,
            parent,
            Role::Parent.as_str(),
            personne,
            hier
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .declarer_deces_personne_for_actor(
            etab,
            cast.direction.user_id,
            Role::Direction.as_str(),
            personne,
            hier,
        )
        .await
        .unwrap();
    assert!(r.liens_clos >= 1);
    let actifs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(actifs, 0);
    let nps: bool = sqlx::query_scalar(
        "SELECT ne_pas_solliciter AND decede_le IS NOT NULL FROM ent_personne_reserve
          WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert!(nps);
}
