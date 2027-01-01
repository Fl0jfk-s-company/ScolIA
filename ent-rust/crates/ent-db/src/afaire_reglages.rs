//! Plage calme (socle 29, R-PO37) : les tâches que l'établissement laisse visibles aux familles le soir et le
//! week-end. La liste est lisible par tous (publiée aux familles) ; seule la direction la change. Aucune
//! notification ne part pour autant : seul l'affichage dans « À faire » change.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::afaire::{ReglageNatureAfaire, ReglagesAfaire};
use uuid::Uuid;

use crate::afaire::{NatureDeclaree, NATURES};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Les natures que la plage calme retient : audience famille ou élève, hors urgences (jamais retenues).
fn retenue(n: &NatureDeclaree) -> bool {
    n.public_famille && !n.urgente
}

fn libelle(n: &NatureDeclaree) -> String {
    n.gabarit
        .split(" — ")
        .next()
        .unwrap_or(n.gabarit)
        .to_string()
}

impl PgEnt {
    pub async fn afaire_reglages(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglagesAfaire, EntDbError> {
        let peut_modifier = match self
            .exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await
        {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertes: Vec<String> = sqlx::query_scalar(
            "SELECT nature_code FROM ent_afaire_nature_reglage
              WHERE etablissement_id = $1 AND ajustement_plage_calme",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let natures = NATURES
            .iter()
            .filter(|n| retenue(n))
            .map(|n| ReglageNatureAfaire {
                code: n.code.to_string(),
                libelle: libelle(n),
                visible_pendant_calme: ouvertes.iter().any(|c| c == n.code),
            })
            .collect();
        Ok(ReglagesAfaire {
            natures,
            peut_modifier,
        })
    }

    pub async fn definir_afaire_visible_pendant_calme(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        visible: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        if !NATURES.iter().any(|n| retenue(n) && n.code == code) {
            return Err(EntDbError::SaisieInvalide("type de démarche inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_afaire_nature_reglage (etablissement_id, nature_code, ajustement_plage_calme, modifie_par)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, nature_code)
             DO UPDATE SET ajustement_plage_calme = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(etab)
        .bind(code)
        .bind(visible)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les tâches déjà retenues apparaissent tout de suite ; l'inverse ne retire rien de ce qui a été vu.
        if visible {
            sqlx::query(
                "UPDATE ent_afaire SET visible_a_partir_de = $3, modifie_le = $3
                  WHERE etablissement_id = $1 AND nature_code = $2 AND visible_a_partir_de > $3",
            )
            .bind(etab)
            .bind(code)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
