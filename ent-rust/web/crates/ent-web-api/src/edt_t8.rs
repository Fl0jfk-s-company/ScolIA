//! Génération et réparation de l'emploi du temps : routes `/edt/…` d'`ent-api` (lots T8b et T16).

use ent_types::edt_t8::{GenerationEdtDto, GenererEdtBody, ReglageCalculDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn generer_edt(
        &self,
        version: Uuid,
        b: &GenererEdtBody,
    ) -> Result<GenerationEdtDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/edt/versions/{version}/generer"),
            Some(corps),
        )
        .await
    }

    pub async fn generations_edt(&self, annee: Uuid) -> Result<Vec<GenerationEdtDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/generations?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn generation_edt(&self, id: Uuid) -> Result<GenerationEdtDto, ApiError> {
        self.appel(Methode::Get, &format!("/edt/generations/{id}"), None)
            .await
    }

    pub async fn reglage_calcul_edt(&self) -> Result<ReglageCalculDto, ApiError> {
        self.appel(Methode::Get, "/edt/calcul/reglage", None).await
    }

    pub async fn ecrire_reglage_calcul_edt(
        &self,
        r: &ReglageCalculDto,
    ) -> Result<ReglageCalculDto, ApiError> {
        let corps = serde_json::to_value(r).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/edt/calcul/reglage", Some(corps))
            .await
    }
}
