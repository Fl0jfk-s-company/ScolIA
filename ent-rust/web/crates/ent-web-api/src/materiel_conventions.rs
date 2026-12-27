//! Conventions avec des tiers et entretien préventif (socle 44, lot RM9) : routes `/materiel/conventions*` et
//! `/materiel/preventif*` d'`ent-api`. Les droits sont vérifiés par le serveur.

use ent_types::materiel_conventions::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn conventions_tableau(&self) -> Result<ConventionsTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/conventions", None)
            .await
    }

    pub async fn conventions_regler(&self, s: &ConventionsReglageDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/conventions/reglage",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn convention_creer(
        &self,
        s: &ConventionSaisieDto,
    ) -> Result<ConventionDto, ApiError> {
        self.appel(Methode::Post, "/materiel/conventions", Some(corps(s)?))
            .await
    }

    pub async fn convention_creneau_ajouter(
        &self,
        id: Uuid,
        s: &ConventionCreneauSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/conventions/{id}/creneaux"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn convention_signer(
        &self,
        id: Uuid,
        s: &ConventionVersionDto,
    ) -> Result<ConventionRapportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/conventions/{id}/signature"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn convention_reserver(&self, id: Uuid) -> Result<ConventionRapportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/conventions/{id}/reservations"),
            None,
        )
        .await
    }

    pub async fn convention_ponctuelle(
        &self,
        id: Uuid,
        s: &ConventionPonctuelleDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/conventions/{id}/ponctuelle"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn convention_resilier(
        &self,
        id: Uuid,
        s: &ConventionVersionDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/conventions/{id}/resiliation"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn preventif_tableau(&self) -> Result<PreventifTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/preventif", None).await
    }

    pub async fn preventif_creer(&self, s: &PreventifSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/preventif", Some(corps(s)?))
            .await
    }

    pub async fn preventif_modifier(
        &self,
        id: Uuid,
        s: &PreventifModifDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/preventif/{id}"),
            Some(corps(s)?),
        )
        .await
    }
}
