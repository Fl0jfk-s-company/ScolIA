//! Socle 5 : combinaisons de choix (STR-99) et scénarios de structure prévisionnelle (STR-98).

use chrono::NaiveDate;
use ent_types::structure_previsions::{
    CombinaisonsDemandeDto, CombinaisonsDto, ScenarioSaisieDto, ScenariosDto,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FichierPdf {
    pub nom: String,
    pub pdf_base64: String,
}

impl ApiClient {
    /// `POST /structure/combinaisons` : lecture et simulation, rien n'est écrit.
    pub async fn combinaisons_choix(
        &self,
        d: &CombinaisonsDemandeDto,
    ) -> Result<CombinaisonsDto, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/structure/combinaisons", Some(corps))
            .await
    }

    pub async fn scenarios_structure(&self, annee_id: Uuid) -> Result<ScenariosDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/scenarios?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// Crée le scénario, ou remplace celui désigné.
    pub async fn enregistrer_scenario(
        &self,
        id: Option<Uuid>,
        s: &ScenarioSaisieDto,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(s).map_err(|e| ApiError::Decodage(e.to_string()))?;
        match id {
            None => {
                self.appel::<()>(Methode::Post, "/structure/scenarios", Some(corps))
                    .await
            }
            Some(id) => {
                self.appel::<()>(
                    Methode::Put,
                    &format!("/structure/scenarios/{id}"),
                    Some(corps),
                )
                .await
            }
        }
    }

    pub async fn retenir_scenario(
        &self,
        id: Uuid,
        presente_le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/structure/scenarios/{id}/retenir"),
            Some(json!({ "presente_le": presente_le })),
        )
        .await
    }

    /// `GET /structure/scenarios/{id}/presentation` : la trame à présenter, en PDF.
    pub async fn presentation_scenario(&self, id: Uuid) -> Result<FichierPdf, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/scenarios/{id}/presentation"),
            None,
        )
        .await
    }

    /// Inscrit le scénario à l'ordre du jour d'une séance d'instance.
    pub async fn inscrire_scenario(&self, id: Uuid, seance: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/structure/scenarios/{id}/seances/{seance}"),
            None,
        )
        .await
    }

    pub async fn supprimer_scenario(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/structure/scenarios/{id}"), None)
            .await
    }
}
