//! Annuaire « Qui appeler ? » : routes `/personnels/telephones` d'`ent-api`.

use ent_types::annuaire_tel::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/personnels/telephones";

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn numeros_lister(&self) -> Result<Vec<NumeroDto>, ApiError> {
        self.appel(Methode::Get, BASE, None).await
    }

    pub async fn numero_enregistrer(
        &self,
        id: Option<Uuid>,
        b: &EnregistrerNumeroBody,
    ) -> Result<Vec<NumeroDto>, ApiError> {
        match id {
            Some(id) => {
                self.appel(Methode::Put, &format!("{BASE}/{id}"), corps(b)?)
                    .await
            }
            None => self.appel(Methode::Post, BASE, corps(b)?).await,
        }
    }

    pub async fn numero_supprimer(&self, id: Uuid) -> Result<Vec<NumeroDto>, ApiError> {
        self.appel(Methode::Delete, &format!("{BASE}/{id}"), None)
            .await
    }

    pub async fn numeros_importer(
        &self,
        b: &ImportNumerosBody,
    ) -> Result<ImportNumerosResultat, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/import"), corps(b)?)
            .await
    }
}
