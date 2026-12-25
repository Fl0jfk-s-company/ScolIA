//! Import STS-web de la structure (socle 9, lot X6, expérimental) : aperçu, puis validation.

use ent_types::imports_sts::{ApercuStsDto, ImportStsBody};

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// Lit l'export et montre ce qui serait créé ; n'écrit rien.
    pub async fn apercu_import_sts_structure(
        &self,
        b: &ImportStsBody,
    ) -> Result<ApercuStsDto, ApiError> {
        self.appel(Methode::Post, "/imports/sts-structure/apercu", corps(b)?)
            .await
    }

    /// Relit l'export et crée ce qui manque (rejouable : l'existant n'est jamais modifié).
    pub async fn valider_import_sts_structure(
        &self,
        b: &ImportStsBody,
    ) -> Result<ApercuStsDto, ApiError> {
        self.appel(Methode::Post, "/imports/sts-structure/valider", corps(b)?)
            .await
    }
}
