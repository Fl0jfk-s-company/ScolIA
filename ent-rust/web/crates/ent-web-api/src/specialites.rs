//! Découverte des spécialités : routes `/specialites` d'`ent-api`.

use ent_types::specialites::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Invalide(e.to_string()))
}

impl ApiClient {
    pub async fn specialites(&self) -> Result<EcranSpeDto, ApiError> {
        self.appel(Methode::Get, "/specialites", None).await
    }

    pub async fn spe_campagne(
        &self,
        id: Option<Uuid>,
        b: &CampagneSpeBody,
    ) -> Result<(), ApiError> {
        match id {
            Some(id) => {
                self.appel(
                    Methode::Put,
                    &format!("/specialites/campagnes/{id}"),
                    corps(b)?,
                )
                .await
            }
            None => {
                self.appel(Methode::Post, "/specialites/campagnes", corps(b)?)
                    .await
            }
        }
    }

    pub async fn spe_creneaux(&self, campagne: Uuid, b: &CreneauxSpeBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/specialites/campagnes/{campagne}/creneaux"),
            corps(b)?,
        )
        .await
    }

    pub async fn spe_supprimer_creneau(&self, id: Uuid, forcer: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/specialites/creneaux/{id}?forcer={forcer}"),
            None,
        )
        .await
    }

    pub async fn spe_choisir(&self, b: &ChoixSpeBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/specialites/choix", corps(b)?)
            .await
    }

    pub async fn spe_retirer(&self, b: &ChoixSpeBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/specialites/choix/retrait", corps(b)?)
            .await
    }

    pub async fn spe_valider(&self, campagne: Uuid, b: &ValidationSpeBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/specialites/campagnes/{campagne}/validation"),
            corps(b)?,
        )
        .await
    }
}
