//! Contrôle commun des éloignements (13/D9, DIS-305) : deux élèves à ne pas mettre ensemble, sans jamais dire
//! pourquoi. Chaque module qui compose un groupe (classe, chambre, sortie) appelle ce contrôle avant d'ajouter
//! un élève. La messagerie garde son propre port (`ent_dis_eloignement_numerique`), la feuille d'appel sa consigne.

use crate::service::{EntDbError, RefusMetier};
use crate::vie_scolaire::db;
use sqlx::PgConnection;
use uuid::Uuid;

/// Refus neutre : ni motif, ni rôle, ni nom de l'autre élève.
pub const REFUS: &str = "Consigne de protection : cet élève ne doit pas être placé avec un des élèves déjà présents. Voyez la vie scolaire.";

pub fn refus() -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, REFUS)
}

/// Combien d'élèves de `autres` sont sous un éloignement en cours avec `eleve`, pour ces portées
/// (`tout` compte toujours).
pub(crate) async fn eloignes_parmi(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    autres: &[Uuid],
    portee: &str,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(DISTINCT CASE WHEN eleve_a_id = $2 THEN eleve_b_id ELSE eleve_a_id END) FROM ent_dis_eloignement
          WHERE etablissement_id = $1 AND leve_le IS NULL AND (fin IS NULL OR fin >= ent_aujourdhui_etab($1))
            AND portee IN ($4, 'tout')
            AND ((eleve_a_id = $2 AND eleve_b_id = ANY($3)) OR (eleve_b_id = $2 AND eleve_a_id = ANY($3)))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(autres)
    .bind(portee)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Même contrôle contre les élèves d'une classe à une date.
pub(crate) async fn eloigne_de_la_classe(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    classe: Uuid,
    date: chrono::NaiveDate,
) -> Result<bool, EntDbError> {
    let membres: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_affectation
          WHERE etablissement_id = $1 AND classe_id = $2 AND eleve_id <> $3
            AND (date_fin IS NULL OR date_fin >= $4)",
    )
    .bind(etab)
    .bind(classe)
    .bind(eleve)
    .bind(date)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(eloignes_parmi(conn, etab, eleve, &membres, "classe").await? > 0)
}
