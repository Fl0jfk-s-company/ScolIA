//! Matériel réservé et mise en place (socle 44, lot RM3) : routes `/materiel/resa*` d'`ent-api`.

use ent_types::materiel_resa::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn resa_tableau(&self) -> Result<ResaTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/resa", None).await
    }

    pub async fn resa_reglage(&self, s: &ReglageResaDto) -> Result<ReglageResaDto, ApiError> {
        self.appel(Methode::Post, "/materiel/resa/reglage", Some(corps(s)?))
            .await
    }

    pub async fn resa_vehicule(&self, s: &VehiculeSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/resa/vehicules", Some(corps(s)?))
            .await
    }

    pub async fn resa_carnet(&self) -> Result<Vec<CarnetLigneDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/resa/carnet", None)
            .await
    }

    pub async fn resa_mises_en_place(&self) -> Result<Vec<MiseEnPlaceDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/resa/mises-en-place", None)
            .await
    }

    pub async fn resa_mise_en_place_faite(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/resa/mises-en-place/{id}/faite"),
            None,
        )
        .await
    }

    pub async fn resa_retirer(&self, id: Uuid, s: &RetraitSaisieDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/resa/{id}/retirer"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn resa_rendre(&self, id: Uuid, s: &RenduSaisieDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/resa/{id}/rendre"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn resa_remplacements(&self, id: Uuid) -> Result<Vec<RemplacementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/materiel/resa/{id}/remplacements"),
            None,
        )
        .await
    }

    pub async fn resa_remplacer(&self, id: Uuid, s: &RemplacerDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/resa/{id}/remplacer"),
            Some(corps(s)?),
        )
        .await
    }
}
