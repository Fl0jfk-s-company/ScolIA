//! Socle 39, ST5 (STG-283) : proposition de note certificative d'un stage, portée aux professeurs de l'élève. ScolIA ne
//! saisit jamais la note : la proposition se lit, le professeur habilité la reporte.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::ref_commun::Acteur;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

#[derive(Debug, Clone, Deserialize)]
pub struct PropositionNote {
    /// Sur 20 ; absente pour retirer la proposition.
    pub note: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteStageProposee {
    pub stage_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub note: f64,
    pub proposee_le: DateTime<Utc>,
}

impl PgEnt {
    /// Le référent ou la direction propose (ou retire) une note pour ce stage.
    pub async fn stage_note_proposer_for_actor(&self, a: &Acteur<'_>, stage: Uuid, p: PropositionNote) -> Result<(), EntDbError> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await.map_err(db)?;
        match p.note {
            Some(n) if n.is_finite() && (0.0..=20.0).contains(&n) => {
                sqlx::query("INSERT INTO ent_stage_note_proposee (etablissement_id, stage_id, note, proposee_par) VALUES ($1, $2, $3::float8::numeric(4,2), $4)
                             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET note = EXCLUDED.note, proposee_par = EXCLUDED.proposee_par, proposee_le = now()")
                    .bind(a.etablissement_id).bind(stage).bind(n).bind(a.user_id).execute(&mut *tx).await.map_err(db)?;
            }
            Some(_) => return Err(refus(RefusMetier::Invalide, "La note va de 0 à 20.")),
            None => {
                sqlx::query("DELETE FROM ent_stage_note_proposee WHERE etablissement_id = $1 AND stage_id = $2")
                    .bind(a.etablissement_id).bind(stage).execute(&mut *tx).await.map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La proposition d'un stage, pour qui suit le dossier.
    pub async fn stage_note_proposee_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> Result<Option<f64>, EntDbError> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await.map_err(db)?;
        let n: Option<f64> = sqlx::query_scalar("SELECT note::float8 FROM ent_stage_note_proposee WHERE etablissement_id = $1 AND stage_id = $2")
            .bind(a.etablissement_id).bind(stage).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Les notes proposées, pour le professeur (ses élèves du jour) ; la direction les voit toutes.
    pub async fn stage_notes_proposees_for_actor(&self, a: &Acteur<'_>) -> Result<Vec<NoteStageProposee>, EntDbError> {
        if Role::parse(a.role).is_none_or(|r| !r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let tout = self.a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        let eleves = if tout { Vec::new() } else { self.eleves_suivis_par_prof_conn(&mut tx, etab, a.user_id, jour).await? };
        type L = (Uuid, Uuid, String, String, Option<NaiveDate>, Option<NaiveDate>, f64, DateTime<Utc>);
        let l: Vec<L> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, btrim(e.prenom || ' ' || e.nom), COALESCE(o.raison_sociale, ''), s.du, s.au, n.note::float8, n.proposee_le
               FROM ent_stage_note_proposee n
               JOIN ent_stage s ON s.etablissement_id = n.etablissement_id AND s.id = n.stage_id
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE n.etablissement_id = $1 AND ($2 OR s.eleve_id = ANY($3)) ORDER BY n.proposee_le DESC LIMIT 500")
            .bind(etab).bind(tout).bind(&eleves).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(stage_id, eleve_id, eleve, organisme, du, au, note, proposee_le)| NoteStageProposee { stage_id, eleve_id, eleve, organisme, du, au, note, proposee_le })
            .collect())
    }
}
