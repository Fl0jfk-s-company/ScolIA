//! Règles de l'établissement (socle 31) : routes `/regles` d'`ent-api`, inchangées.

use ent_types::regles::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn regles(&self) -> Result<PageReglesDto, ApiError> {
        self.appel(Methode::Get, "/regles", None).await
    }

    pub async fn regle_creer(&self, b: &NouvelleRegleBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/regles",
            Some(json!({ "recette": b.recette, "seuil": b.seuil, "jours": b.jours, "niveau": b.niveau })),
        )
        .await
    }

    pub async fn regle_simuler(&self, version: Uuid) -> Result<SimulationRegleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/regles/versions/{version}/simulation"),
            None,
        )
        .await
    }

    /// `action` : `valider`, `suspendre` ou `reprendre`.
    pub async fn regle_version_action(&self, version: Uuid, action: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/versions/{version}/{action}"),
            None,
        )
        .await
    }

    pub async fn regle_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/regles/{id}"), None)
            .await
    }

    pub async fn regle_journal(&self, id: Uuid) -> Result<Vec<ExecutionRegleDto>, ApiError> {
        self.appel(Methode::Get, &format!("/regles/{id}/journal"), None)
            .await
    }

    pub async fn regle_exclusions(&self, id: Uuid) -> Result<Vec<ExclusionRegleDto>, ApiError> {
        self.appel(Methode::Get, &format!("/regles/{id}/exclusions"), None)
            .await
    }

    pub async fn regle_exclure(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/{id}/exclusions"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn regle_reintegrer(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/regles/{id}/exclusions/{eleve}"),
            None,
        )
        .await
    }

    /// `Some((motif, jours))` suspend toutes les règles ; `None` les relance.
    pub async fn regles_geler(&self, gel: Option<(&str, u16)>) -> Result<(), ApiError> {
        match gel {
            Some((motif, jours)) => {
                self.appel(
                    Methode::Post,
                    "/regles/gel",
                    Some(json!({ "motif": motif, "jours": jours })),
                )
                .await
            }
            None => self.appel(Methode::Delete, "/regles/gel", None).await,
        }
    }
}
