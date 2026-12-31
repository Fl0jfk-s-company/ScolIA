//! Socle 37, ORI-161 (R-OR21) : la psychologue choisit de partager au fil de parcours un fait d'entretien, **sans aucun contenu**.
//! Son dossier reste au socle 36 ; par défaut rien n'est partagé. Migration 8654.

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauFaitPsy {
    pub eleve_id: Uuid,
    pub tenu_le: NaiveDate,
    #[serde(default)]
    pub avec_famille: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FaitPsyVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub tenu_le: NaiveDate,
    pub avec_famille: bool,
}

impl PgEnt {
    pub async fn orientation_fait_psy_partager_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauFaitPsy,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if n.tenu_le > self.aujourdhui_etablissement_conn(&mut tx, etab).await? {
            return Err(refus(
                RefusMetier::Invalide,
                "Un entretien partagé a déjà eu lieu.",
            ));
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(n.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_fait_psy (id, etablissement_id, eleve_id, tenu_le, avec_famille, saisi_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(n.eleve_id).bind(n.tenu_le).bind(n.avec_famille).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les faits que la personne a elle-même partagés (elle seule les liste et les retire).
    pub async fn orientation_faits_psy_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FaitPsyVue>, EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, bool)> = sqlx::query_as(
            "SELECT f.id, e.id, e.nom, e.prenom, f.tenu_le, f.avec_famille FROM ent_ori_fait_psy f
               JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id
              WHERE f.etablissement_id = $1 AND f.saisi_par = $2 AND f.retire_le IS NULL ORDER BY f.tenu_le DESC, f.id LIMIT 200")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, nom, prenom, tenu_le, avec_famille)| FaitPsyVue {
                    id,
                    eleve_id,
                    nom,
                    prenom,
                    tenu_le,
                    avec_famille,
                },
            )
            .collect())
    }

    pub async fn orientation_fait_psy_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::SuiviPsySaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_ori_fait_psy SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND saisi_par = $3 AND retire_le IS NULL")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
