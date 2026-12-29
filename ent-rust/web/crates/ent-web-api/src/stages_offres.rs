//! Stages : offres et candidatures, avenants, accueil au lycée, reprise de l'ancien module.

use chrono::NaiveDate;
use ent_types::edt_s2::JourFermeDto;
use ent_types::stages_accueil::*;
use ent_types::stages_avenants::*;
use ent_types::stages_offres::*;
use ent_types::stages_reprise::*;
use serde::de::DeserializeOwned;
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn offres_envoyer<T: Serialize, R: DeserializeOwned>(
        &self,
        chemin: &str,
        b: &T,
    ) -> Result<R, ApiError> {
        let b = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, chemin, Some(b)).await
    }

    pub async fn stages_offres(&self) -> Result<Vec<OffreStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/offres", None).await
    }

    pub async fn stages_deposer_offre(&self, b: &DeposerOffreBody) -> Result<Uuid, ApiError> {
        self.offres_envoyer("/stages/offres", b).await
    }

    pub async fn stages_decider_offre(
        &self,
        id: Uuid,
        b: &DeciderOffreBody,
    ) -> Result<(), ApiError> {
        self.offres_envoyer(&format!("/stages/offres/{id}/decision"), b)
            .await
    }

    pub async fn stages_candidater(
        &self,
        offre: Uuid,
        b: &CandidaterBody,
    ) -> Result<Uuid, ApiError> {
        self.offres_envoyer(&format!("/stages/offres/{offre}/candidatures"), b)
            .await
    }

    pub async fn stages_candidatures(&self) -> Result<Vec<CandidatureStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/candidatures", None).await
    }

    pub async fn stages_changer_candidature(
        &self,
        id: Uuid,
        b: &EtatCandidatureBody,
    ) -> Result<(), ApiError> {
        self.offres_envoyer(&format!("/stages/candidatures/{id}"), b)
            .await
    }

    pub async fn stages_avenants(
        &self,
        stage: Option<Uuid>,
    ) -> Result<Vec<AvenantStageDto>, ApiError> {
        let q = stage.map(|s| format!("?stage={s}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/stages/avenants{q}"), None)
            .await
    }

    pub async fn stages_demander_avenant(
        &self,
        stage: Uuid,
        b: &DemanderAvenantBody,
    ) -> Result<Uuid, ApiError> {
        self.offres_envoyer(&format!("/stages/dossiers/{stage}/avenants"), b)
            .await
    }

    pub async fn stages_decider_avenant(
        &self,
        id: Uuid,
        b: &DeciderAvenantBody,
    ) -> Result<(), ApiError> {
        self.offres_envoyer(&format!("/stages/avenants/{id}/decision"), b)
            .await
    }

    pub async fn stages_signer_avenant(
        &self,
        id: Uuid,
        b: &SignerAvenantBody,
    ) -> Result<(), ApiError> {
        self.offres_envoyer(&format!("/stages/avenants/{id}/signature"), b)
            .await
    }

    pub async fn stages_pdf_avenant(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/avenants/{id}/pdf"))
            .await
    }

    pub async fn stages_accueils(&self) -> Result<Vec<AccueilInterneDto>, ApiError> {
        self.appel(Methode::Get, "/stages/accueils", None).await
    }

    pub async fn stages_accueillir(&self, b: &AccueillirBody) -> Result<Uuid, ApiError> {
        self.offres_envoyer("/stages/accueils", b).await
    }

    pub async fn stages_retirer_accueil(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/accueils/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn stages_analyser_reprise(
        &self,
        b: &ExportAncienStages,
    ) -> Result<AnalyseRepriseDto, ApiError> {
        self.offres_envoyer("/stages/reprise/analyse", b).await
    }

    pub async fn stages_appliquer_reprise(
        &self,
        b: &AppliquerRepriseBody,
    ) -> Result<BilanRepriseDto, ApiError> {
        self.offres_envoyer("/stages/reprise", b).await
    }

    /// Jours sans les cours habituels de l'élève connecté (en stage, ou accueilli au lycée).
    pub async fn edt_mes_jours_de_stage(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<JourFermeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/mes-jours-de-stage?du={du}&au={au}"),
            None,
        )
        .await
    }
}
