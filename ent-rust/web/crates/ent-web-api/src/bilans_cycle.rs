//! Bilan de fin de cycle (socle 22, C4) : routes `/evaluations/bilans-cycle*` d'`ent-api`.

use ent_types::evaluations::{
    BilanClasseDto, BilanCycleBody, BilanCycleDto, BilanDossierDto, DemandeAppuiBody, VisaLotDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn bilans_classes(&self) -> Result<Vec<(Uuid, String)>, ApiError> {
        self.appel(Methode::Get, "/evaluations/bilans-cycle/classes", None)
            .await
    }

    pub async fn bilans_classe(&self, classe: Uuid) -> Result<BilanClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/bilans-cycle/classes/{classe}"),
            None,
        )
        .await
    }

    pub async fn bilans_relancer(&self, classe: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/classes/{classe}/relance"),
            None,
        )
        .await
    }

    /// CMP-254 : visa en lot, avec les exclus.
    pub async fn bilans_viser_classe(&self, classe: Uuid) -> Result<VisaLotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/classes/{classe}/viser"),
            None,
        )
        .await
    }

    /// CMP-248 : demander un appui à un collègue.
    pub async fn bilan_demander(&self, eleve: Uuid, b: &DemandeAppuiBody) -> Result<(), ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/evaluations/eleves/{eleve}/bilans-cycle/demandes"),
            Some(corps),
        )
        .await
    }

    pub async fn bilan_dossier(&self, eleve: Uuid) -> Result<BilanDossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/eleves/{eleve}/bilans-cycle/dossier"),
            None,
        )
        .await
    }

    pub async fn bilans_eleve(&self, eleve: Uuid) -> Result<Vec<BilanCycleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/evaluations/eleves/{eleve}/bilans-cycle"),
            None,
        )
        .await
    }

    pub async fn bilan_saisir(&self, b: &BilanCycleBody) -> Result<BilanCycleDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/evaluations/bilans-cycle", Some(corps))
            .await
    }

    pub async fn bilan_arreter(&self, id: Uuid) -> Result<BilanCycleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/{id}/valider"),
            None,
        )
        .await
    }

    pub async fn bilan_viser(&self, id: Uuid) -> Result<BilanCycleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/{id}/viser"),
            None,
        )
        .await
    }

    pub async fn bilan_rouvrir(&self, id: Uuid, motif: &str) -> Result<BilanCycleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/{id}/rouvrir"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn bilan_avis(
        &self,
        eleve: Uuid,
        composante: &str,
        niveau: Option<i16>,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/eleves/{eleve}/bilans-cycle/avis"),
            Some(json!({ "composante": composante, "niveau_suggere": niveau, "texte": texte })),
        )
        .await
    }

    pub async fn bilan_papier(&self, id: Uuid, signataire: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/bilans-cycle/{id}/connaissance-papier"),
            Some(json!({ "signataire": signataire })),
        )
        .await
    }

    pub async fn bilan_prendre_connaissance(&self, eleve: Uuid, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/evaluations/eleves/{eleve}/bilans-cycle/{id}/connaissance"),
            None,
        )
        .await
    }
}
