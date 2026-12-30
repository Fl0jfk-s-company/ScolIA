//! Socle 49, compléments : organismes à payer, garanties, protections, attestations, retours DSN. Types
//! d'`ent-types::paie_complements`.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn paie_compl_lire<T: DeserializeOwned>(&self, chemin: &str) -> Result<T, ApiError> {
        self.appel(Methode::Get, chemin, None).await
    }

    pub async fn paie_compl_envoyer<B: Serialize, T: DeserializeOwned>(
        &self,
        chemin: &str,
        b: &B,
    ) -> Result<T, ApiError> {
        let v = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, chemin, Some(v)).await
    }

    /// Geste sans corps.
    pub async fn paie_compl_geste<T: DeserializeOwned>(&self, chemin: &str) -> Result<T, ApiError> {
        self.appel(Methode::Post, chemin, Some(json!({}))).await
    }

    /// Prépare le fichier de virement d'un règlement à un organisme.
    pub async fn paie_compl_fichier_organisme<T: DeserializeOwned>(
        &self,
        id: Uuid,
    ) -> Result<T, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/organismes/{id}/fichier"),
            Some(json!({})),
        )
        .await
    }

    /// Empreinte d'une DSN déposée, à joindre à l'enregistrement d'un retour.
    pub async fn paie_dsn_empreinte(&self, id: Uuid) -> Result<String, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/garanties/dsn/{id}/empreinte"),
            None,
        )
        .await
    }
}
