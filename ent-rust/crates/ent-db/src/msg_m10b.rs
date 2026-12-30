//! Messagerie, lot M10b (`docs/socles/16_MESSAGERIE.md` §14, §15.6, MSG-224, MSG-225) : gel et levée du gel d'un fil.
//!
//! * **Geler** : direction ou CPE (la CPE seulement sur un fil qu'elle peut lire) ; le fil passe à `gele`, l'état d'avant est
//!   gardé. Un fil gelé n'est ni clos (M9a, M11a ne prennent que les fils `ouvert`), ni proposé à l'élimination (M11a).
//!   Geler un fil déjà gelé ne change rien. Le gel ne donne aucun accès au contenu.
//! * **Lever** : direction seulement, motif en code ; le fil retrouve son état d'avant.
//! * Motifs en codes : aucun texte libre, donc aucune donnée personnelle dans le journal ni dans l'événement.

use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde_json::json;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

pub const MOTIFS_GEL: &[&str] = &[
    "harcelement",
    "maltraitance",
    "procedure",
    "signalement",
    "autre",
];
pub const MOTIFS_LEVEE: &[&str] = &["procedure_close", "decision_direction", "erreur"];

impl PgEnt {
    /// MSG-224 : gèle un fil. Retourne `true` si le gel a été posé, `false` s'il l'était déjà.
    pub async fn geler_fil_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<bool, EntDbError> {
        let parsed = Role::parse(role);
        let direction = matches!(parsed, Some(Role::Admin | Role::Direction));
        if !direction && !matches!(parsed, Some(Role::Cpe)) {
            return Err(EntDbError::Forbidden);
        }
        if !MOTIFS_GEL.contains(&motif) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !direction && !self.actor_can_access_fil(etab, actor, role, &fil).await? {
            return Err(introuvable());
        }
        self.poser_gel(etab, actor, fil_id, motif).await
    }

    /// Pose le gel sans contrôle de rôle : l'appelant a déjà contrôlé (geste de gel, signalement grave).
    pub(crate) async fn poser_gel(
        &self,
        etab: Uuid,
        actor: Uuid,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_msg_fil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat,)) = etat else {
            return Err(introuvable());
        };
        if etat == "gele" {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO ent_msg_gel (id, etablissement_id, fil_id, etat_avant, motif, pose_par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fil_id)
        .bind(&etat)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_msg_fil SET etat = 'gele' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(fil_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.publier_gel(
            etab,
            actor,
            fil_id,
            types::MESSAGERIE_FIL_GELE,
            json!({ "motif": motif }),
        )
        .await?;
        Ok(true)
    }

    /// MSG-225 : lève le gel (direction seulement, motif en code). Retourne `false` si le fil n'était pas gelé.
    pub async fn lever_gel_fil_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        motif_levee: &str,
    ) -> Result<bool, EntDbError> {
        self.exiger_direction_msg(role).await?;
        if !MOTIFS_LEVEE.contains(&motif_levee) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant: Option<(String,)> = sqlx::query_as(
            "UPDATE ent_msg_gel SET leve_par_user_id = $3, leve_le = now(), motif_levee = $4
              WHERE etablissement_id = $1 AND fil_id = $2 AND leve_le IS NULL RETURNING etat_avant",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(actor)
        .bind(motif_levee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((avant,)) = avant else {
            return Ok(false);
        };
        sqlx::query("UPDATE ent_msg_fil SET etat = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'gele'")
            .bind(etab)
            .bind(fil_id)
            .bind(&avant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.publier_gel(
            etab,
            actor,
            fil_id,
            types::MESSAGERIE_GEL_LEVE,
            json!({ "motif": motif_levee }),
        )
        .await?;
        Ok(true)
    }

    async fn publier_gel(
        &self,
        etab: Uuid,
        actor: Uuid,
        fil_id: Uuid,
        type_name: &str,
        payload: serde_json::Value,
    ) -> Result<(), EntDbError> {
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: type_name.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil_id,
                eleve_id: None,
                payload,
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(())
    }
}
