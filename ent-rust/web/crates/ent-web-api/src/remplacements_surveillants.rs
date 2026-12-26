//! Remplacements de surveillants : routes `/personnels/remplacements-surveillants` d'`ent-api`.

use ent_types::remplacements_surveillants::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/personnels/remplacements-surveillants";

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn rsv_lister(&self) -> Result<Vec<DemandeRemplacementDto>, ApiError> {
        self.appel(Methode::Get, BASE, None).await
    }

    pub async fn rsv_conservation(&self) -> Result<ConservationRsvDto, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/reglage"), None)
            .await
    }

    pub async fn rsv_regler_conservation(
        &self,
        b: &ConservationRsvDto,
    ) -> Result<ConservationRsvDto, ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/reglage"), corps(b)?)
            .await
    }

    pub async fn rsv_creer(
        &self,
        b: &NouvelleDemandeRemplacement,
    ) -> Result<Vec<DemandeRemplacementDto>, ApiError> {
        self.appel(Methode::Post, BASE, corps(b)?).await
    }

    pub async fn rsv_repondre(
        &self,
        id: Uuid,
        b: &ReponsesRemplacementBody,
    ) -> Result<Vec<DemandeRemplacementDto>, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/{id}/reponses"), corps(b)?)
            .await
    }

    pub async fn rsv_choisir(
        &self,
        id: Uuid,
        b: &ChoisirRemplacantBody,
    ) -> Result<Vec<DemandeRemplacementDto>, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/{id}/choix"), corps(b)?)
            .await
    }

    pub async fn rsv_annuler(&self, id: Uuid) -> Result<Vec<DemandeRemplacementDto>, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/{id}/annulation"), None)
            .await
    }
}
