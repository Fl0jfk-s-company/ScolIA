//! Saisie par cours (socle 22) : routes `/competences/cours*`. Méthodes préfixées `cmpcl_`. Aucune réponse n'est gardée.

use ent_types::competences_suivi::{
    BilanSynthesesLotDto, CoursCompetencesDto, EleveCoursDto, LigneSyntheseCoursDto,
    SynthesesLotDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn cmpcl_cours(&self) -> Result<Vec<CoursCompetencesDto>, ApiError> {
        self.appel(Methode::Get, "/competences/cours", None).await
    }

    pub async fn cmpcl_eleves(&self, cours: Uuid) -> Result<Vec<EleveCoursDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/cours/{cours}/eleves"),
            None,
        )
        .await
    }

    pub async fn cmpcl_syntheses(
        &self,
        cours: Uuid,
        periode: Uuid,
    ) -> Result<Vec<LigneSyntheseCoursDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/cours/{cours}/syntheses?periode_id={periode}"),
            None,
        )
        .await
    }

    pub async fn cmpcl_enregistrer_syntheses(
        &self,
        cours: Uuid,
        lot: &SynthesesLotDto,
    ) -> Result<BilanSynthesesLotDto, ApiError> {
        let corps = serde_json::to_value(lot).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Put,
            &format!("/competences/cours/{cours}/syntheses"),
            Some(corps),
        )
        .await
    }
}
