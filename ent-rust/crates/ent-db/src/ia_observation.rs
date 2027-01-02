//! Socle 30, CH10 : tâches **en observation** (AST-209, AST-244). Une tâche en observation est fermée à tous, sauf à qui
//! règle l'assistant (`ia.parametrer`), qui la rouvre après examen. Un signalement de contenu sensible la met en
//! observation tout seul, si l'établissement a gardé l'automatisme.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::notif_modules::{Avis, notifier_comptes};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct Observation {
    pub tache_code: String,
    pub origine: String,
    pub depuis: chrono::DateTime<chrono::Utc>,
}

pub(crate) async fn en_observation(conn: &mut PgConnection, etab: Uuid, tache: &str) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ia_observation WHERE etablissement_id = $1 AND tache_code = $2)")
        .bind(etab)
        .bind(tache)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Inscrit la tâche ; `false` si elle l'était déjà.
pub(crate) async fn inscrire(
    conn: &mut PgConnection,
    etab: Uuid,
    tache: &str,
    origine: &str,
    par: Uuid,
) -> Result<bool, EntDbError> {
    let n = sqlx::query(
        "INSERT INTO ent_ia_observation (etablissement_id, tache_code, origine, par_user_id) VALUES ($1,$2,$3,$4) \
         ON CONFLICT (etablissement_id, tache_code) DO NOTHING",
    )
    .bind(etab)
    .bind(tache)
    .bind(origine)
    .bind(par)
    .execute(conn)
    .await
    .map_err(db)?
    .rows_affected();
    Ok(n == 1)
}

impl PgEnt {
    /// Après un signalement : prévient les personnes qui règlent l'assistant (sans dire qui a signalé).
    pub(crate) async fn ia_observation_prevenir(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        tache: &str,
        fait: Uuid,
    ) -> Result<(), EntDbError> {
        let comptes = self.porteurs_du_droit_conn(conn, etab, Action::IaParametrer).await?;
        let avis = Avis {
            etablissement_id: etab,
            kind: "ia.tache_observation",
            titre: "Assistant : une fonction est mise en observation",
            corps: "Un contenu sensible a été signalé. La fonction est fermée jusqu'à votre examen.",
            eleve_id: None,
            objet_id: etab,
            cle: format!("ia:observation:{etab}:{tache}:{fait}"),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        Ok(())
    }

    pub async fn ia_observations(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Observation>, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::IaParametrer).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as(
            "SELECT tache_code, origine, depuis FROM ent_ia_observation WHERE etablissement_id = $1 ORDER BY depuis",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Met une tâche en observation (`true`) ou la rouvre (`false`). `ia.parametrer`.
    pub async fn ia_observation_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
        observer: bool,
    ) -> Result<(), EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::IaParametrer).await? {
            return Err(EntDbError::Forbidden);
        }
        let Some(tache) = ent_ia::tache(tache_code) else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if observer {
            inscrire(&mut tx, etab, tache.code, "manuelle", acteur).await?;
        } else {
            sqlx::query("DELETE FROM ent_ia_observation WHERE etablissement_id = $1 AND tache_code = $2")
                .bind(etab)
                .bind(tache.code)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
