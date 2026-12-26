//! Socle 47 (pilotage) : **lecture des périodes existantes** (droit `pilotage.lire`). Les clients en lecture seule (mobile) retrouvent ainsi la
//! période du jour, du mois ou de l'année sans devoir en ouvrir une (`pilotage_periode_assurer` exige `pilotage.parametrer`) ni lire le
//! référentiel. Les périodes sont ouvertes chaque nuit par le calcul de nuit (lot PI4) ; une période absente n'est jamais créée ici.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

/// Une période de calcul de l'établissement.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct PeriodePilotageLue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

/// Nombre maximal de périodes rendues (les plus récentes d'abord) : borne la réponse.
pub const PERIODES_MAX: i64 = 400;

impl PgEnt {
    /// Les périodes de l'établissement, les plus récentes d'abord (début décroissant, puis nature). `nature` filtre si elle est donnée.
    /// Droit `pilotage.lire` ; cloisonné par établissement.
    pub async fn pilotage_periodes_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: Option<&str>,
    ) -> Result<Vec<PeriodePilotageLue>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PilotageLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<PeriodePilotageLue> = sqlx::query_as(
            "SELECT id, annee_id, nature, debut, fin FROM pil_periode \
              WHERE etablissement_id = $1 AND ($2::text IS NULL OR nature = $2) \
              ORDER BY debut DESC, fin DESC, nature, id LIMIT $3",
        )
        .bind(etab)
        .bind(nature)
        .bind(PERIODES_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}
