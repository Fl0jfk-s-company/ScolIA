//! Socle 40, RES-120 : un élève dont l'inscription est **validée** et dont le régime comprend des repas est inscrit au
//! service sans geste du secrétariat (qui ajuste ensuite). Seuls les élèves qui n'ont **jamais** eu de jours de repas sont
//! concernés : un retrait fait à la main n'est jamais défait.

use crate::restauration_r1;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use uuid::Uuid;

impl PgEnt {
    /// Renvoie le nombre d'élèves inscrits au service.
    pub async fn repas_inscrire_valides_a(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab)
            .await
            .map_err(restauration_r1::db)?;
        let candidats: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT d.eleve_id FROM ent_inscription_dossier d
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.etat = 'validee' AND d.eleve_id IS NOT NULL
                AND (e.date_sortie IS NULL OR e.date_sortie >= $2)
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_grille_repas g WHERE g.etablissement_id = d.etablissement_id AND g.eleve_id = d.eleve_id)
              LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(restauration_r1::db)?;
        tx.commit().await.map_err(restauration_r1::db)?;
        if candidats.is_empty() {
            return Ok(0);
        }
        self.repas_poser_selon_regime(etab, &candidats, jour).await
    }

    /// La tâche, tous établissements (toutes les quinze minutes).
    pub async fn repas_inscriptions_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("repas_inscriptions_validees"),
        )
        .await
        .map_err(restauration_r1::db)?
        {
            let jour = self.aujourdhui_etablissement(etab).await?;
            match self.repas_inscrire_valides_a(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "inscription à la restauration non posée pour un établissement")
                }
            }
        }
        Ok(total)
    }
}
