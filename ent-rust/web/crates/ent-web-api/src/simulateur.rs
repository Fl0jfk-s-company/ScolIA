//! Simulateur d'effectifs et de moyens : routes `/pilotage/simulateur` d'`ent-api`.

use ent_types::simulateur::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/pilotage/simulateur";

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn simulateur_scenarios(&self) -> Result<Vec<SimScenarioResume>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/scenarios"), None)
            .await
    }

    pub async fn simulateur_creer(
        &self,
        b: &CreerScenarioBody,
    ) -> Result<SimScenarioDto, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/scenarios"), corps(b)?)
            .await
    }

    pub async fn simulateur_scenario(&self, id: Uuid) -> Result<SimScenarioDto, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/scenarios/{id}"), None)
            .await
    }

    pub async fn simulateur_modifier(
        &self,
        id: Uuid,
        b: &ModifierScenarioBody,
    ) -> Result<SimScenarioDto, ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/scenarios/{id}"), corps(b)?)
            .await
    }

    pub async fn simulateur_dupliquer(&self, id: Uuid) -> Result<SimScenarioDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/scenarios/{id}/dupliquer"),
            None,
        )
        .await
    }

    pub async fn simulateur_archiver(&self, id: Uuid) -> Result<Vec<SimScenarioResume>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/scenarios/{id}/archiver"),
            None,
        )
        .await
    }

    pub async fn simulateur_comparer(&self, ids: &[Uuid]) -> Result<Vec<SimScenarioDto>, ApiError> {
        let ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
        self.appel(
            Methode::Get,
            &format!("{BASE}/comparer?ids={}", ids.join(",")),
            None,
        )
        .await
    }

    pub async fn simulateur_csv(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.absp_csv(&format!("{BASE}/scenarios/{id}/export.csv"))
            .await
    }
}
