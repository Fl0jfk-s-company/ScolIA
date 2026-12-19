//! Socle 30 (assistant IA), lot CH4b : marque « hors IA » d'un élève (migration 2605, R-CH31, AST-242).
//!
//! Une marque ouverte écarte l'élève de **toute** fiche de contexte envoyée à un modèle, pour tous les profils. Elle n'empêche aucune
//! lecture déterministe. Elle est posée puis levée, jamais effacée (une marque ouverte par élève, l'historique reste). Chaque pose ou
//! levée laisse une trace dans `ent_journal_modif` (domaine `ia`, identifiants seulement).
//!
//! Droit : tant que l'action dédiée du catalogue (`ia.exclusion.poser`) n'existe pas, poser ou lever demande `ia.parametrer`.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use std::collections::HashSet;
use uuid::Uuid;

/// Qui a demandé la marque (liste fermée de la migration).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemandePar {
    Responsable,
    EleveMajeur,
    Etablissement,
}

impl DemandePar {
    fn code(self) -> &'static str {
        match self {
            DemandePar::Responsable => "responsable",
            DemandePar::EleveMajeur => "eleve_majeur",
            DemandePar::Etablissement => "etablissement",
        }
    }
}

async fn journaliser(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    action: &str,
    libelle: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,$3,'ia',$4,$5,'{}'::jsonb,false,$6, now())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(action)
    .bind(libelle)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Pose la marque « hors IA » d'un élève. Poser une marque déjà ouverte est sans effet (rend `false`).
    pub async fn ia_exclusion_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        demandee_par: DemandePar,
    ) -> Result<bool, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(refus("élève introuvable"));
        }
        let pose = sqlx::query(
            "INSERT INTO ent_ia_exclusion (etablissement_id, eleve_id, posee_par_user_id, demandee_par) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (etablissement_id, eleve_id) WHERE levee_le IS NULL DO NOTHING",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .bind(demandee_par.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            > 0;
        if pose {
            journaliser(
                &mut tx,
                etab,
                eleve,
                "ia.exclusion_posee",
                "Élève marqué « hors IA »",
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(pose)
    }

    /// Lève la marque ouverte d'un élève. Sans marque ouverte : sans effet (rend `false`).
    pub async fn ia_exclusion_lever(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let levee = sqlx::query(
            "UPDATE ent_ia_exclusion SET levee_le = now(), levee_par_user_id = $3 \
             WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            > 0;
        if levee {
            journaliser(
                &mut tx,
                etab,
                eleve,
                "ia.exclusion_levee",
                "Marque « hors IA » levée",
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(levee)
    }

    /// Parmi ces élèves, ceux qui portent une marque ouverte. Lue par la construction du contexte, **avant** toute lecture destinée au
    /// modèle (R-CH31) : aucun contrôle de droit ici, ce n'est pas une donnée qu'on montre mais un filtre qu'on applique.
    pub async fn ia_exclus_parmi(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        if eleves.is_empty() {
            return Ok(HashSet::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_ia_exclusion WHERE etablissement_id = $1 AND levee_le IS NULL AND eleve_id = ANY($2)",
        )
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ids.into_iter().collect())
    }
}
