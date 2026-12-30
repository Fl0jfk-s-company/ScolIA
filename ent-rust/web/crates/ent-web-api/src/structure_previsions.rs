//! Socle 5 : combinaisons de choix (STR-99) et scénarios de structure prévisionnelle (STR-98).

use chrono::NaiveDate;
use ent_types::structure_previsions::{
    CombinaisonsDemandeDto, CombinaisonsDto, ScenarioSaisieDto, ScenariosDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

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

    pub async fn supprimer_scenario(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/structure/scenarios/{id}"), None)
            .await
    }
}
