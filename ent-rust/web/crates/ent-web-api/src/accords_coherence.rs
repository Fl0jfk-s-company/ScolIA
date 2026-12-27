//! Cohérence accord ↔ usage (socle 18, lot FO5) : routes `/accords/coherence`, `/accords/usages` et `/accords/mes/usages`
//! d'`ent-api`. Droits et verdicts sont décidés par le serveur.

use ent_types::accords_coherence::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /accords/coherence`.
    pub async fn accords_coherence(&self) -> Result<CoherenceDto, ApiError> {
        self.appel(Methode::Get, "/accords/coherence", None).await
    }

    /// `POST /accords/coherence/controler`.
    pub async fn accords_coherence_controler(&self) -> Result<BilanControle, ApiError> {
        self.appel(
            Methode::Post,
            "/accords/coherence/controler",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /accords/coherence/{id}/traiter` (204).
    pub async fn accords_traiter_incoherence(
        &self,
        id: Uuid,
        b: &TraiterIncoherenceBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accords/coherence/{id}/traiter"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    /// `POST /accords/usages`.
    pub async fn accords_declarer_usages(
        &self,
        b: &DeclarerUsagesBody,
    ) -> Result<BilanDeclaration, ApiError> {
        self.appel(Methode::Post, "/accords/usages", Some(corps(b)?))
            .await
    }

    /// `POST /accords/usages/{id}/retirer` (204).
    pub async fn accords_retirer_usage(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accords/usages/{id}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    /// `GET /accords/mes/usages`.
    pub async fn accords_mes_usages(&self) -> Result<Vec<MonUsageDto>, ApiError> {
        self.appel(Methode::Get, "/accords/mes/usages", None).await
    }
}
