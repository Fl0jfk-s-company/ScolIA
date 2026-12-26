//! Autorisations demandées aux familles (socle 18), côté direction : catalogue, activation, publication du texte.

use serde::Deserialize;
use serde_json::Value;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AutorisationCatalogue {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VersionTexteAccord {
    pub numero: i32,
    pub texte: String,
    #[serde(default)]
    pub publiee_le: Option<String>,
    #[serde(default)]
    pub texte_relu_le: Option<String>,
}

impl ApiClient {
    pub async fn accords_catalogue_etablissement(
        &self,
    ) -> Result<Vec<AutorisationCatalogue>, ApiError> {
        self.appel(Methode::Get, "/accords/catalogue", None).await
    }

    pub async fn accords_versions(&self, code: &str) -> Result<Vec<VersionTexteAccord>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/objets/{code}/versions"),
            None,
        )
        .await
    }

    pub async fn accords_activer(&self, code: &str) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/activer"))
            .await
    }

    pub async fn accords_desactiver(&self, code: &str) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/desactiver"))
            .await
    }

    pub async fn accords_publier(&self, code: &str) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/versions/publier"))
            .await
    }

    pub async fn accords_relire(&self, code: &str, numero: i32) -> Result<(), ApiError> {
        self.geste_accord(format!("/accords/objets/{code}/versions/{numero}/relire"))
            .await
    }

    async fn geste_accord(&self, chemin: String) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, &chemin, Some(serde_json::json!({})))
            .await
            .map(|_| ())
    }
}
