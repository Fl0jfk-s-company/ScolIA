//! Évaluations, lot V3f « barème détaillé » (socle 21, EVA-262 à EVA-264, CE-39, CE-83) : exercices, réussite par
//! exercice, détail des points par élève, conversion avec aperçu et empreinte, visibilité pour l'élève. Routes
//! `/eva/v3f/*` d'`ent-api/src/evaluations_v3f.rs` ; types d'`ent-types::evaluations_v3f`. Les droits, les versions, la
//! somme des maximums et l'empreinte de conversion sont décidés par le serveur.

use ent_types::evaluations_v3f::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /eva/v3f/dupliquer` : copie, sans résultats, dans un de ses cours.
    pub async fn eva3f_dupliquer(&self, b: &DupliquerBody) -> Result<DuplicationDto, ApiError> {
        self.appel(Methode::Post, "/eva/v3f/dupliquer", corps(b)?)
            .await
    }

    /// Détail par exercice d'une note publiée, si le professeur a choisi de le montrer.
    pub async fn eva3f_detail_famille(
        &self,
        eleve: Uuid,
        evaluation: Uuid,
    ) -> Result<DetailFamilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v3f/eleves/{eleve}/evaluations/{evaluation}/detail"),
            None,
        )
        .await
    }

    /// `GET /eva/v3f/evaluations/{id}/bareme`.
    pub async fn eva3f_bareme(&self, evaluation: Uuid) -> Result<BaremeDetailleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v3f/evaluations/{evaluation}/bareme"),
            None,
        )
        .await
    }

    /// `PUT /eva/v3f/evaluations/{id}/bareme` : définit ou redéfinit les exercices (liste vide : retire le détail).
    pub async fn eva3f_definir_bareme(
        &self,
        evaluation: Uuid,
        b: &DefinirBaremeBody,
    ) -> Result<BaremeDetailleDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/eva/v3f/evaluations/{evaluation}/bareme"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /eva/v3f/evaluations/{id}/bareme/visibilite` : montrer ou cacher le détail à l'élève et à sa famille.
    pub async fn eva3f_visibilite(
        &self,
        evaluation: Uuid,
        b: &VisibiliteDetailBody,
    ) -> Result<BaremeDetailleDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/eva/v3f/evaluations/{evaluation}/bareme/visibilite"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v3f/evaluations/{id}/details` : grille de détail du professeur.
    pub async fn eva3f_details(&self, evaluation: Uuid) -> Result<DetailsEvaluationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v3f/evaluations/{evaluation}/details"),
            None,
        )
        .await
    }

    /// `POST /eva/v3f/evaluations/{id}/details` : un retour par élève (écrit, inchangé, conflit, refusé).
    pub async fn eva3f_saisir_details(
        &self,
        evaluation: Uuid,
        b: &SaisirDetailsBody,
    ) -> Result<SaisirDetailsRetourDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v3f/evaluations/{evaluation}/details"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v3f/evaluations/{id}/conversion/apercu` : rien n'est écrit, rend l'empreinte.
    pub async fn eva3f_apercu_conversion(
        &self,
        evaluation: Uuid,
        b: &ConversionBody,
    ) -> Result<ApercuConversionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v3f/evaluations/{evaluation}/conversion/apercu"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v3f/evaluations/{id}/conversion` : exige l'empreinte de l'aperçu et un motif.
    pub async fn eva3f_appliquer_conversion(
        &self,
        evaluation: Uuid,
        b: &AppliquerConversionBody,
    ) -> Result<ConversionAppliqueeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v3f/evaluations/{evaluation}/conversion"),
            corps(b)?,
        )
        .await
    }
}
