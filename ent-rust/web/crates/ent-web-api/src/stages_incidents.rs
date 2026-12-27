//! Incidents d'un stage (socle 39, lot ST3) : routes d'`ent-api/src/stages_incidents.rs`.

use ent_types::stages_incidents::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn stages_incident<T: serde::Serialize>(
        &self,
        id: Uuid,
        suite: &str,
        b: &T,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/stages/dossiers/{id}/incidents/{suite}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn stages_alertes_introuvables(&self) -> Result<Vec<AlerteIntrouvableDto>, ApiError> {
        self.appel(Methode::Get, "/stages/alertes-introuvables", None)
            .await
    }

    pub async fn stages_incidents(&self, id: Uuid) -> Result<IncidentsStageDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/incidents"),
            None,
        )
        .await
    }

    /// `geste` : `suspension`, `interruption` ou `rupture`.
    pub async fn stages_arreter(
        &self,
        id: Uuid,
        geste: &str,
        b: &ArretStageBody,
    ) -> Result<(), ApiError> {
        self.stages_incident(id, geste, b).await
    }

    pub async fn stages_reprendre(&self, id: Uuid, b: &JourStageBody) -> Result<(), ApiError> {
        self.stages_incident(id, "reprise", b).await
    }

    pub async fn stages_jour_au_lycee(&self, id: Uuid, b: &JourStageBody) -> Result<(), ApiError> {
        self.stages_incident(id, "jour-au-lycee", b).await
    }

    pub async fn stages_ouvrir_accident(
        &self,
        id: Uuid,
        b: &AccidentStageBody,
    ) -> Result<(), ApiError> {
        self.stages_incident(id, "accidents", b).await
    }

    pub async fn stages_piece_accident(
        &self,
        id: Uuid,
        accident: Uuid,
        b: &JourStageBody,
    ) -> Result<(), ApiError> {
        self.stages_incident(id, &format!("accidents/{accident}/piece"), b)
            .await
    }

    pub async fn stages_interdire_organisme(
        &self,
        id: Uuid,
        b: &InterdireOrganismeStageBody,
    ) -> Result<(), ApiError> {
        self.stages_incident(id, "interdiction-organisme", b).await
    }
}
