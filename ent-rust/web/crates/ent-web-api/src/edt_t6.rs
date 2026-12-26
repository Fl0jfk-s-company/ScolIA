//! Contraintes et diagnostic d'emploi du temps : routes `/edt/…` d'`ent-api` (lots T6 et T7).

use ent_types::edt_t6::{ContrainteEdtDto, DiagnosticEdtDto, NouvelleContrainteEdtBody};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn contraintes_edt(&self, annee: Uuid) -> Result<Vec<ContrainteEdtDto>, ApiError> {
        let chemin = format!("/edt/annees/{annee}/contraintes");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn creer_contrainte_edt(
        &self,
        b: &NouvelleContrainteEdtBody,
    ) -> Result<ContrainteEdtDto, ApiError> {
        let chemin = format!("/edt/annees/{}/contraintes", b.annee_id);
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, &chemin, Some(corps)).await
    }

    pub async fn retirer_contrainte_edt(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/edt/contraintes/{id}"), None)
            .await
    }

    pub async fn diagnostic_version_edt(
        &self,
        version: Uuid,
    ) -> Result<DiagnosticEdtDto, ApiError> {
        let chemin = format!("/edt/versions/{version}/diagnostic");
        self.appel(Methode::Get, &chemin, None).await
    }
}
