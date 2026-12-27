//! Socle 22, lot C2 : compétences portées par une évaluation (`/competences/evaluations/{id}`). Rien n'est gardé.

use ent_types::competences_suivi::{ChoisirElementsDto, GrilleCompetencesDto, SaisirColonnesDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn cmp_grille_evaluation(&self, id: Uuid) -> Result<GrilleCompetencesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/evaluations/{id}"),
            None,
        )
        .await
    }

    pub async fn cmp_grille_elements(
        &self,
        id: Uuid,
        corps: &ChoisirElementsDto,
    ) -> Result<GrilleCompetencesDto, ApiError> {
        let corps = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Put,
            &format!("/competences/evaluations/{id}/elements"),
            Some(corps),
        )
        .await
    }

    pub async fn cmp_grille_saisir(
        &self,
        id: Uuid,
        corps: &SaisirColonnesDto,
    ) -> Result<GrilleCompetencesDto, ApiError> {
        let corps = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/competences/evaluations/{id}/positionnements"),
            Some(corps),
        )
        .await
    }
}
