//! Publications, lots AN2b et AN6 : accord de l'auteur, délégations, budget, lettre, résumé.

use chrono::NaiveDate;
use ent_types::publications::{
    AssemblerLettreBody, BudgetAttentionDto, CandidatLettreDto, DelegationsValidationDto,
    NouvelleDelegationBody, PublicationDto, ResumeHebdoDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn modifier_et_renvoyer_publication(
        &self,
        id: Uuid,
        titre: &str,
        chapeau: Option<&str>,
        texte: &str,
        commentaire: &str,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/modifier-et-renvoyer"),
            Some(json!({ "titre": titre, "chapeau": chapeau, "corps": texte, "commentaire": commentaire })),
        )
        .await
    }

    pub async fn accords_publications(&self) -> Result<Vec<PublicationDto>, ApiError> {
        self.appel(Methode::Get, "/publications/accords-attendus", None)
            .await
    }

    pub async fn accepter_modification_publication(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/accepter-modification"),
            Some(json!({ "version": version })),
        )
        .await
    }

    pub async fn delegations_validation(&self) -> Result<DelegationsValidationDto, ApiError> {
        self.appel(Methode::Get, "/publications/delegations", None)
            .await
    }

    pub async fn deleguer_validation(&self, b: &NouvelleDelegationBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/publications/delegations", Some(corps(b)?))
            .await
    }

    pub async fn revoquer_delegation_validation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/publications/delegations/{id}"),
            None,
        )
        .await
    }

    pub async fn retirer_publication_erreur_audience(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/retirer-erreur-audience"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn budget_publication(&self, id: Uuid) -> Result<BudgetAttentionDto, ApiError> {
        self.appel(Methode::Get, &format!("/publications/{id}/budget"), None)
            .await
    }

    pub async fn candidats_lettre(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CandidatLettreDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/publications/lettre/candidats?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn assembler_lettre(
        &self,
        b: &AssemblerLettreBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(Methode::Post, "/publications/lettre", Some(corps(b)?))
            .await
    }

    pub async fn mon_resume_publications(&self) -> Result<ResumeHebdoDto, ApiError> {
        self.appel(Methode::Get, "/publications/mon-resume", None)
            .await
    }

    pub async fn definir_resume_publications(&self, recevoir: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/publications/mon-resume",
            Some(corps(&ResumeHebdoDto { recevoir })?),
        )
        .await
    }
}
