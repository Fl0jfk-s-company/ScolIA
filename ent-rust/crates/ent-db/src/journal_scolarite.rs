//! Trace des décisions de la direction sur la découverte des spécialités et la répartition des classes.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::service::EntDbError;
use crate::vie_scolaire::db;

pub(crate) async fn tracer(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    module: &str,
    campagne: Uuid,
    eleve: Option<Uuid>,
    action: &str,
    detail: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_rep_journal (id, etablissement_id, module, campagne_id, eleve_id, action, detail, par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(module)
    .bind(campagne)
    .bind(eleve)
    .bind(action)
    .bind(detail.chars().take(200).collect::<String>())
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}
