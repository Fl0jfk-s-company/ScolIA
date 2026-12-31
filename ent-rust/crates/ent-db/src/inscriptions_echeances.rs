//! I8 : à l'échéance de la réinscription, les familles restées sans réponse sont classées selon le
//! mode de la campagne (`tacite` : reconduction confirmée ; sinon `sans_reponse`). Une famille ou le
//! secrétariat peut revenir dessus ensuite (réouverture).

use ent_events::{types, AggregateKind};
use serde_json::json;
use uuid::Uuid;

use chrono::NaiveDate;

use crate::inscriptions::{commit, db, dossier_tx, publier, transitionner_tx};
use crate::inscriptions_etats::Cause;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{ContexteSysteme, TenantTx};

impl PgEnt {
    /// Idempotente : seuls les dossiers encore `a_confirmer` dont l'échéance est passée.
    pub async fn clore_reinscriptions_echues_tache(&self) -> Result<i64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            ContexteSysteme::JobPlanifie("reinscriptions_sans_reponse"),
            "SELECT DISTINCT etablissement_id FROM ent_inscription_campagne
              WHERE nature = 'reinscription' AND statut <> 'brouillon' AND date_limite_famille IS NOT NULL",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let candidats: Vec<(Uuid, Option<String>, NaiveDate)> = sqlx::query_as(
                "SELECT d.id, c.mode_reinscription, GREATEST(d.echeance_famille, c.date_limite_famille)
                   FROM ent_inscription_dossier d
                   JOIN ent_inscription_campagne c
                     ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
                  WHERE d.etablissement_id = $1 AND d.nature = 'reinscription' AND d.etat = 'a_confirmer'
                    AND c.statut <> 'brouillon' AND c.date_limite_famille IS NOT NULL
                    AND GREATEST(d.echeance_famille, c.date_limite_famille) < ent_aujourdhui_etab($1)",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            drop(tx);
            // Une transaction par dossier : un dossier en échec n'en retient aucun autre.
            for (id, mode, echeance) in candidats {
                match self
                    .clore_une_reinscription(etab, id, mode.as_deref(), echeance, aujourdhui)
                    .await
                {
                    Ok(true) => total += 1,
                    Ok(false) => {}
                    Err(e) => tracing::warn!("réinscription sans réponse : {e}"),
                }
            }
        }
        // Même passage quotidien : les contacts sans geste depuis trois ans sont effacés (I10).
        self.purger_contacts_echus_tache().await?;
        Ok(total)
    }

    async fn clore_une_reinscription(
        &self,
        etab: Uuid,
        id: Uuid,
        mode: Option<&str>,
        echeance: NaiveDate,
        aujourdhui: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une fermeture du secrétariat reporte l'échéance.
        if crate::inscriptions_modele::echeance_effective_tx(&mut tx, etab, echeance).await?
            >= aujourdhui
        {
            return Ok(false);
        }
        let d = dossier_tx(&mut tx, etab, id).await?;
        if d.etat != "a_confirmer" {
            return Ok(false);
        }
        let (vers, motif) = if mode == Some("tacite") {
            ("confirmee", "échéance passée : reconduction tacite")
        } else {
            ("sans_reponse", "échéance passée sans réponse de la famille")
        };
        let n = transitionner_tx(&mut tx, etab, &d, vers, Cause::Etape, Some(motif), None).await?;
        publier(
            &mut tx,
            etab,
            types::ADMISSION_ETAPE_CHANGEE,
            AggregateKind::Admission,
            id,
            d.eleve_id,
            json!({ "dossier_id": id, "de": d.etat, "vers": n.etat }),
            None,
        )
        .await?;
        commit(tx).await?;
        Ok(true)
    }
}
