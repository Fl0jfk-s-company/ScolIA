//! Campagne de vœux des professeurs : routes `/edt/voeux/…` d'`ent-api` (socle 10, lot T6).

use ent_types::edt_voeux::{
    ArbitrageVoeuBody, CampagneVoeuxDto, NouvelleCampagneVoeuxBody, RelanceVoeuxDto,
    SyntheseVoeuxDto, VoeuEdtBody, VoeuEdtDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(b: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn edt_voeux_campagnes(&self) -> Result<Vec<CampagneVoeuxDto>, ApiError> {
        self.appel(Methode::Get, "/edt/voeux/campagnes", None).await
    }

    pub async fn edt_voeux_creer_campagne(
        &self,
        b: &NouvelleCampagneVoeuxBody,
    ) -> Result<CampagneVoeuxDto, ApiError> {
        self.appel(Methode::Post, "/edt/voeux/campagnes", Some(corps(b)?))
            .await
    }

    pub async fn edt_voeux_ouvrir(&self, campagne: Uuid) -> Result<CampagneVoeuxDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/ouvrir");
        self.appel(Methode::Post, &chemin, None).await
    }

    pub async fn edt_voeux_relancer(&self, campagne: Uuid) -> Result<RelanceVoeuxDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/relancer");
        self.appel(Methode::Post, &chemin, None).await
    }

    pub async fn edt_voeux_clore(&self, campagne: Uuid) -> Result<CampagneVoeuxDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/clore");
        self.appel(Methode::Post, &chemin, None).await
    }

    pub async fn edt_voeux_synthese(&self, campagne: Uuid) -> Result<SyntheseVoeuxDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/synthese");
        self.appel(Methode::Get, &chemin, None).await
    }

    /// Tous les vœux d'une campagne (`edt.voeux_gerer`).
    pub async fn edt_voeux_campagne(&self, campagne: Uuid) -> Result<Vec<VoeuEdtDto>, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/voeux");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn edt_voeux_mes(&self, campagne: Uuid) -> Result<Vec<VoeuEdtDto>, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/mes-voeux");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn edt_voeu_poser(
        &self,
        campagne: Uuid,
        b: &VoeuEdtBody,
    ) -> Result<VoeuEdtDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/voeux");
        self.appel(Methode::Post, &chemin, Some(corps(b)?)).await
    }

    pub async fn edt_voeu_modifier(
        &self,
        voeu: Uuid,
        b: &VoeuEdtBody,
    ) -> Result<VoeuEdtDto, ApiError> {
        let chemin = format!("/edt/voeux/{voeu}");
        self.appel(Methode::Put, &chemin, Some(corps(b)?)).await
    }

    pub async fn edt_voeu_retirer(&self, voeu: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/edt/voeux/{voeu}"), None)
            .await
    }

    pub async fn edt_voeux_reconduction(
        &self,
        campagne: Uuid,
    ) -> Result<Vec<VoeuEdtDto>, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/reconduction");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn edt_voeu_reconduire(
        &self,
        campagne: Uuid,
        voeu: Uuid,
    ) -> Result<VoeuEdtDto, ApiError> {
        let chemin = format!("/edt/voeux/campagnes/{campagne}/reconduire/{voeu}");
        self.appel(Methode::Post, &chemin, None).await
    }

    pub async fn edt_voeu_arbitrer(
        &self,
        voeu: Uuid,
        b: &ArbitrageVoeuBody,
    ) -> Result<VoeuEdtDto, ApiError> {
        let chemin = format!("/edt/voeux/{voeu}/arbitrage");
        self.appel(Methode::Post, &chemin, Some(corps(b)?)).await
    }
}
