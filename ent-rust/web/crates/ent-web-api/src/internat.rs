//! Internat (socle 41, lots I2 « La nuit ») : appels de la nuit, pointage, clôture, validation, cas ouverts.
//! Routes d'`ent-api/src/internat_nuit.rs`, types de `ent-types::internat_nuit`. Le serveur décide des droits
//! (`internat.lire`, `internat.appel`, `internat.appel.valider`), du périmètre, des élèves protégés (jamais nommés) et
//! de l'état de l'appel ; l'écran ne calcule rien.

use chrono::NaiveDate;
use ent_types::internat_nuit::{
    AppelDto, AppelOuvertureDto, AppelVueDto, CasDto, ClotureResultatDto, PointageResultatDto,
    PointageSaisieDto, ToutPresentSaisieDto, ValidationResultatDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /internat/appels?nuit=` : les appels d'une nuit.
    pub async fn internat_appels(&self, nuit: NaiveDate) -> Result<Vec<AppelDto>, ApiError> {
        self.appel(Methode::Get, &format!("/internat/appels?nuit={nuit}"), None)
            .await
    }

    /// `POST /internat/appels` : ouvre un appel (liste figée à l'ouverture).
    pub async fn internat_ouvrir_appel(
        &self,
        corps: &AppelOuvertureDto,
    ) -> Result<AppelVueDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/internat/appels", Some(v)).await
    }

    /// `GET /internat/appels/{id}` : la vue d'appel.
    pub async fn internat_vue_appel(&self, id: Uuid) -> Result<AppelVueDto, ApiError> {
        self.appel(Methode::Get, &format!("/internat/appels/{id}"), None)
            .await
    }

    /// `POST /internat/appels/{id}/pointages`.
    pub async fn internat_pointer(
        &self,
        id: Uuid,
        corps: &PointageSaisieDto,
    ) -> Result<PointageResultatDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/pointages"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/appels/{id}/tous-presents` : tous les élèves d'une chambre.
    pub async fn internat_tous_presents(
        &self,
        id: Uuid,
        corps: &ToutPresentSaisieDto,
    ) -> Result<Vec<PointageResultatDto>, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/tous-presents"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/appels/{id}/cloture`.
    pub async fn internat_cloturer(&self, id: Uuid) -> Result<ClotureResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /internat/appels/{id}/validation`.
    pub async fn internat_valider(&self, id: Uuid) -> Result<ValidationResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/validation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /internat/cas?nuit=` : les cas de la nuit.
    pub async fn internat_cas(&self, nuit: NaiveDate) -> Result<Vec<CasDto>, ApiError> {
        self.appel(Methode::Get, &format!("/internat/cas?nuit={nuit}"), None)
            .await
    }
}
