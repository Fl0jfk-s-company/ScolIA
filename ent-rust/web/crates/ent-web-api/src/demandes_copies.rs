//! Reprographie (socle 44, lot RM5) : routes `/demandes/copies…`. Le serveur décide de tout ; ce client transporte.

use chrono::NaiveDate;
use ent_types::demandes::{
    AgentCopiesDto, CompteursCopiesDto, DepotCopiesDto, DepotCopiesResultatDto, DetailCopiesDto,
    FichierCopiesDto, FichierCopiesEnvoiDto, LienCopiesDto, NouveauLieuCopiesDto, OptionsCopiesDto,
    ProblemeCopiesDto, ReceptionnaireCopiesDto, ReglageSiteCopiesDto, TransfertCopiesDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    async fn copies_vide(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(methode, chemin, corps).await
    }

    /// `GET /demandes/copies/options` : sites, lieux, classes et effectifs, mes droits.
    pub async fn copies_options(&self) -> Result<OptionsCopiesDto, ApiError> {
        self.appel(Methode::Get, "/demandes/copies/options", None)
            .await
    }

    /// `POST /demandes/copies/fichiers` : dépose un fichier à imprimer.
    pub async fn copies_deposer_fichier(
        &self,
        f: &FichierCopiesEnvoiDto,
    ) -> Result<FichierCopiesDto, ApiError> {
        self.appel(Methode::Post, "/demandes/copies/fichiers", Some(corps(f)?))
            .await
    }

    pub async fn copies_retirer_fichier(&self, id: Uuid) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Delete,
            &format!("/demandes/copies/fichiers/{id}"),
            None,
        )
        .await
    }

    /// `POST /demandes/copies`.
    pub async fn copies_demander(
        &self,
        d: &DepotCopiesDto,
    ) -> Result<DepotCopiesResultatDto, ApiError> {
        self.appel(Methode::Post, "/demandes/copies", Some(corps(d)?))
            .await
    }

    pub async fn copies_detail(&self, id: Uuid) -> Result<DetailCopiesDto, ApiError> {
        self.appel(Methode::Get, &format!("/demandes/copies/{id}"), None)
            .await
    }

    /// Lien court vers un fichier (droits contrôlés, lecture journalisée).
    pub async fn copies_lien(&self, id: Uuid, fichier: Uuid) -> Result<LienCopiesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/demandes/copies/{id}/fichiers/{fichier}/lien"),
            None,
        )
        .await
    }

    pub async fn copies_retiree(&self, id: Uuid) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Post,
            &format!("/demandes/copies/{id}/retiree"),
            None,
        )
        .await
    }

    pub async fn copies_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Post,
            &format!("/demandes/copies/{id}/annuler"),
            None,
        )
        .await
    }

    pub async fn copies_probleme(&self, id: Uuid, probleme: &str) -> Result<(), ApiError> {
        let b = ProblemeCopiesDto {
            probleme: probleme.to_string(),
        };
        self.copies_vide(
            Methode::Post,
            &format!("/demandes/copies/{id}/probleme"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn copies_transferer(&self, id: Uuid, site_id: Uuid) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Post,
            &format!("/demandes/copies/{id}/transferer"),
            Some(corps(&TransfertCopiesDto { site_id })?),
        )
        .await
    }

    pub async fn copies_regler_site(
        &self,
        site: Uuid,
        r: &ReglageSiteCopiesDto,
    ) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Put,
            &format!("/demandes/copies/sites/{site}"),
            Some(corps(r)?),
        )
        .await
    }

    pub async fn copies_ajouter_lieu(&self, site: Uuid, libelle: &str) -> Result<(), ApiError> {
        let b = NouveauLieuCopiesDto {
            libelle: libelle.to_string(),
        };
        self.copies_vide(
            Methode::Post,
            &format!("/demandes/copies/sites/{site}/lieux"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn copies_agents(&self) -> Result<Vec<AgentCopiesDto>, ApiError> {
        self.appel(Methode::Get, "/demandes/copies/agents", None)
            .await
    }

    pub async fn copies_designer(
        &self,
        site: Uuid,
        agent_id: Uuid,
        designer: bool,
    ) -> Result<(), ApiError> {
        self.copies_vide(
            Methode::Put,
            &format!("/demandes/copies/sites/{site}/receptionnaires"),
            Some(corps(&ReceptionnaireCopiesDto { agent_id, designer })?),
        )
        .await
    }

    pub async fn copies_compteurs(&self, mois: NaiveDate) -> Result<CompteursCopiesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/demandes/copies/compteurs?mois={mois}"),
            None,
        )
        .await
    }
}
