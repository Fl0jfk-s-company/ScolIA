//! Socle 39, lot ST8 : paquet d'une période, rapport et oral, conventions importées, immersion.

use ent_types::stages_college::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn college_poster<B: serde::Serialize, T: serde::de::DeserializeOwned>(
        &self,
        chemin: &str,
        b: &B,
    ) -> Result<T, ApiError> {
        let b = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, chemin, Some(b)).await
    }

    async fn college_envoyer<B: serde::Serialize>(
        &self,
        chemin: &str,
        b: &B,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.college_poster(chemin, b).await?;
        Ok(())
    }

    pub async fn stages_paquet(&self, periode: Uuid) -> Result<PaquetDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/paquets/{periode}"), None)
            .await
    }

    pub async fn stages_paquet_ouvrir(&self, periode: Uuid) -> Result<OuvertureLotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/paquets/{periode}/ouverture"),
            None,
        )
        .await
    }

    pub async fn stages_paquet_relancer(
        &self,
        periode: Uuid,
    ) -> Result<RelancesPaquetDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/paquets/{periode}/relances"),
            None,
        )
        .await
    }

    pub async fn stages_mes_rapports(&self) -> Result<Vec<RapportOralDto>, ApiError> {
        self.appel(Methode::Get, "/stages/mes-rapports", None).await
    }

    pub async fn stages_rapport(&self, id: Uuid) -> Result<RapportOralDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/rapport"),
            None,
        )
        .await
    }

    pub async fn stages_deposer_rapport(
        &self,
        id: Uuid,
        b: &DeposerRapportBody,
    ) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/dossiers/{id}/rapport"), b)
            .await
    }

    pub async fn stages_rapport_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/dossiers/{id}/rapport/pdf"))
            .await
    }

    pub async fn stages_avis_rapport(&self, id: Uuid, b: &AvisRapportBody) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/dossiers/{id}/rapport/avis"), b)
            .await
    }

    pub async fn stages_planifier_oral(&self, id: Uuid, b: &OralStageDto) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/dossiers/{id}/oral"), b)
            .await
    }

    pub async fn stages_imports(&self) -> Result<Vec<ImportConventionDto>, ApiError> {
        self.appel(Methode::Get, "/stages/imports", None).await
    }

    pub async fn stages_importer(
        &self,
        b: &ImporterConventionsBody,
    ) -> Result<Vec<ResultatImportDto>, ApiError> {
        self.college_poster("/stages/imports", b).await
    }

    pub async fn stages_import_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/imports/{id}/pdf"))
            .await
    }

    pub async fn stages_confirmer_import(
        &self,
        id: Uuid,
        b: &ConfirmerImportBody,
    ) -> Result<ImportConventionDto, ApiError> {
        self.college_poster(&format!("/stages/imports/{id}/confirmation"), b)
            .await
    }

    pub async fn stages_rejeter_import(
        &self,
        id: Uuid,
        b: &RejeterImportBody,
    ) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/imports/{id}/rejet"), b)
            .await
    }

    pub async fn stages_immersions(&self) -> Result<Vec<ImmersionDto>, ApiError> {
        self.appel(Methode::Get, "/stages/immersions", None).await
    }

    pub async fn stages_creer_immersion(
        &self,
        b: &CreerImmersionBody,
    ) -> Result<ImmersionDto, ApiError> {
        self.college_poster("/stages/immersions", b).await
    }

    pub async fn stages_convention_immersion(
        &self,
        id: Uuid,
        b: &ConventionImmersionBody,
    ) -> Result<ImmersionDto, ApiError> {
        self.college_poster(&format!("/stages/immersions/{id}/convention"), b)
            .await
    }

    pub async fn stages_immersion_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/immersions/{id}/convention/pdf"))
            .await
    }

    pub async fn stages_presence_immersion(
        &self,
        id: Uuid,
        b: &PresenceImmersionBody,
    ) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/immersions/{id}/presences"), b)
            .await
    }

    pub async fn stages_annuler_immersion(
        &self,
        id: Uuid,
        b: &AnnulerImmersionBody,
    ) -> Result<(), ApiError> {
        self.college_envoyer(&format!("/stages/immersions/{id}/annulation"), b)
            .await
    }
}
