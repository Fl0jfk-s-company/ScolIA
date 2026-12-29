//! Plan de classe (N5). Routes `/cahier/plan-classe/*` d'`ent-api` ; types d'`ent-types::plan_classe`.

use ent_types::plan_classe::{PlanClasseBody, PlanClasseDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /cahier/plan-classe/cours/{cours}` : le plan du cours et ses élèves du jour.
    pub async fn plan_classe(&self, cours: Uuid) -> Result<PlanClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cahier/plan-classe/cours/{cours}"),
            None,
        )
        .await
    }

    /// `PUT /cahier/plan-classe/cours/{cours}` : enregistre tout le plan.
    pub async fn plan_classe_enregistrer(
        &self,
        cours: Uuid,
        corps: &PlanClasseBody,
    ) -> Result<PlanClasseDto, ApiError> {
        let corps = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Put,
            &format!("/cahier/plan-classe/cours/{cours}"),
            Some(corps),
        )
        .await
    }
}
