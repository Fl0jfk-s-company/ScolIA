//! Messagerie, lot M10c (`docs/socles/16_MESSAGERIE.md` §14, MSG-220, MSG-222, MSG-230) : signalements.
//!
//! * **Signaler** : tout participant du fil (contrôle `actor_can_access_fil`, 404 uniforme sinon), en un geste, motif en code,
//!   sur le fil ou sur un message du fil. Pour `harcelement` et `maltraitance`, le fil est **gelé aussitôt** (preuve, §14) et la
//!   réponse porte le rappel du 3018 (harcèlement) ou du 119 (maltraitance). **Aucun avis automatique** à la famille.
//! * **Traiter** : direction seulement ; décisions `classe`, `gel`, `transmis` (la transmission est une décision humaine,
//!   hors messagerie : parcours information préoccupante du socle 36). La liste des signalements ouverts ne contient aucun contenu.

use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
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

pub const MOTIFS_SIGNALEMENT: &[&str] =
    &["harcelement", "maltraitance", "injure", "menace", "autre"];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SignalementPose {
    pub signalement_id: Uuid,
    pub fil_gele: bool,
    /// Numéro à rappeler à la personne qui signale (3018 harcèlement, 119 maltraitance).
    pub rappel: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SignalementOuvert {
    pub id: Uuid,
    pub fil_id: Uuid,
    pub message_id: Option<Uuid>,
    pub motif: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

impl PgEnt {
    /// MSG-220 : signale un fil ou un message.
    pub async fn signaler_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        message_id: Option<Uuid>,
        motif: &str,
    ) -> Result<SignalementPose, EntDbError> {
        if !MOTIFS_SIGNALEMENT.contains(&motif) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, actor, role, &fil).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(m) = message_id {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_msg WHERE etablissement_id = $1 AND id = $2 AND fil_id = $3)",
            )
            .bind(etab)
            .bind(m)
            .bind(fil_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_msg_signalement (id, etablissement_id, fil_id, message_id, signale_par_user_id, motif)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(fil_id)
        .bind(message_id)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Un signalement déjà ouvert du même signaleur sur la même cible : on le rend, sans doublon.
        let (id,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM ent_msg_signalement WHERE etablissement_id = $1 AND fil_id = $2 AND signale_par_user_id = $3
                AND message_id IS NOT DISTINCT FROM $4 AND etat = 'ouvert' ORDER BY cree_le LIMIT 1",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(actor)
        .bind(message_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let grave = matches!(motif, "harcelement" | "maltraitance");
        if grave {
            self.poser_gel(etab, actor, fil_id, motif).await?;
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_SIGNALEMENT_CREE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil_id,
                eleve_id: None,
                payload: json!({ "signalement": id, "motif": motif }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(SignalementPose {
            signalement_id: id,
            fil_gele: grave,
            rappel: match motif {
                "harcelement" => Some("3018"),
                "maltraitance" => Some("119"),
                _ => None,
            },
        })
    }

    /// MSG-222 : signalements ouverts (direction), sans contenu.
    pub async fn signalements_ouverts_for_actor(
        &self,
        etab: Uuid,
        _actor: Uuid,
        role: &str,
    ) -> Result<Vec<SignalementOuvert>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, SignalementOuvert>(
            "SELECT id, fil_id, message_id, motif, cree_le FROM ent_msg_signalement
              WHERE etablissement_id = $1 AND etat = 'ouvert' ORDER BY cree_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(v)
    }

    /// MSG-222 : traite un signalement (direction). `gel` gèle le fil ; `transmis` est la décision humaine de transmettre.
    pub async fn traiter_signalement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        signalement_id: Uuid,
        decision: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(decision, "classe" | "gel" | "transmis") {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, String)> = sqlx::query_as(
            "UPDATE ent_msg_signalement SET etat = 'traite', decision = $3, traite_par_user_id = $4, traite_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert' RETURNING fil_id, motif",
        )
        .bind(etab)
        .bind(signalement_id)
        .bind(decision)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((fil_id, motif)) = r else {
            return Err(EntDbError::Forbidden);
        };
        tx.commit().await.map_err(db)?;
        if decision == "gel" {
            let m = if matches!(motif.as_str(), "harcelement" | "maltraitance") {
                motif.as_str()
            } else {
                "signalement"
            };
            self.poser_gel(etab, actor, fil_id, m).await?;
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_SIGNALEMENT_TRAITE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil_id,
                eleve_id: None,
                payload: json!({ "signalement": signalement_id, "decision": decision }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(())
    }
}
