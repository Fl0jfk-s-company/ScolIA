//! Composition des cercles du suivi (socle 36, SO1) : membres, adultes de confiance, levée d'un empêchement et journal des accès.

use crate::{ApiClient, ApiError, Methode};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AdulteConfianceDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub du: NaiveDate,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub peut_lire: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntreeAccesSuiviDto {
    pub id: Uuid,
    pub casquette: String,
    pub categorie: String,
    pub le: DateTime<Utc>,
    #[serde(default)]
    pub acteur_nom: String,
}

impl ApiClient {
    async fn geste_suivi(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<Value>,
    ) -> Result<(), ApiError> {
        self.appel::<Value>(methode, chemin, corps)
            .await
            .map(|_| ())
    }

    /// `POST /suivi/cercles/{cercle}/membres`.
    pub async fn suivi_membre_ajouter(
        &self,
        cercle: &str,
        agent: Uuid,
        role_cercle: &str,
    ) -> Result<(), ApiError> {
        self.geste_suivi(
            Methode::Post,
            &format!("/suivi/cercles/{cercle}/membres"),
            Some(json!({ "agent_id": agent, "role_cercle": role_cercle })),
        )
        .await
    }

    /// `DELETE /suivi/cercles/membres/{id}` (204).
    pub async fn suivi_membre_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/suivi/cercles/membres/{id}"),
            None,
        )
        .await
    }

    /// `POST /suivi/cellule-protection/empechements/{id}/levee`.
    pub async fn suivi_empechement_lever(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/cellule-protection/empechements/{id}/levee"),
            None,
        )
        .await
    }

    pub async fn suivi_adultes_confiance(&self) -> Result<Vec<AdulteConfianceDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/adultes-de-confiance", None)
            .await
    }

    pub async fn suivi_adulte_designer(&self, agent: Uuid) -> Result<(), ApiError> {
        self.geste_suivi(
            Methode::Post,
            "/suivi/adultes-de-confiance",
            Some(json!({ "agent_id": agent })),
        )
        .await
    }

    pub async fn suivi_adulte_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/suivi/adultes-de-confiance/{id}"),
            None,
        )
        .await
    }

    /// `GET /suivi/journal/{cercle}` : réservé au titulaire du cercle et au DPO ; la lecture est tracée.
    pub async fn suivi_journal(&self, cercle: &str) -> Result<Vec<EntreeAccesSuiviDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/journal/{cercle}?limite=100"),
            None,
        )
        .await
    }
}
