//! Départ guidé d'un agent (socle 6, lot P7) : routes `/personnels/agents/{id}/departs` et `/personnels/departs/{id}`
//! d'`ent-api`, inchangées. Droit `personnels.gerer` décidé par le serveur ; types d'`ent-types::personnels_depart`.

use chrono::NaiveDate;
use ent_types::personnels_depart::DepartDto;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/agents/{id}/departs` : départs de l'agent, du plus récent au plus ancien.
    pub async fn departs_agent(&self, agent: Uuid) -> Result<Vec<DepartDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/agents/{agent}/departs"),
            None,
        )
        .await
    }

    /// `POST /personnels/agents/{id}/departs` (201) : planifie le départ ; le motif est un code fermé.
    pub async fn planifier_depart(
        &self,
        agent: Uuid,
        date_depart: NaiveDate,
        motif_fin: &str,
    ) -> Result<DepartDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/departs"),
            Some(json!({ "date_depart": date_depart, "motif_fin": motif_fin })),
        )
        .await
    }

    /// `POST /personnels/departs/{id}/execution` : exécute (refusé tant que des éléments commencent après le départ).
    pub async fn executer_depart(&self, depart: Uuid) -> Result<DepartDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/departs/{depart}/execution"),
            None,
        )
        .await
    }

    /// `POST /personnels/departs/{id}/annulation`.
    pub async fn annuler_depart(&self, depart: Uuid) -> Result<DepartDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/departs/{depart}/annulation"),
            None,
        )
        .await
    }

    /// `POST /messagerie/departs/{user_id}/redistribuer` : confier les conversations d'un partant (direction).
    pub async fn msg_confier_conversations(
        &self,
        partant: Uuid,
        successeur: Uuid,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/departs/{partant}/redistribuer"),
            Some(serde_json::json!({ "successeur_user_id": successeur })),
        )
        .await
    }
}
