//! Répartition dans les classes : routes `/repartitions` d'`ent-api`.

use ent_types::repartition::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Invalide(e.to_string()))
}

impl ApiClient {
    pub async fn repartitions(&self) -> Result<EcranRepDto, ApiError> {
        self.appel(Methode::Get, "/repartitions", None).await
    }

    pub async fn rep_campagne(
        &self,
        id: Option<Uuid>,
        b: &CampagneRepBody,
    ) -> Result<(), ApiError> {
        match id {
            Some(id) => {
                self.appel(Methode::Put, &format!("/repartitions/{id}"), corps(b)?)
                    .await
            }
            None => self.appel(Methode::Post, "/repartitions", corps(b)?).await,
        }
    }

    pub async fn rep_avis(&self, id: Uuid, eleve: Uuid, b: &AvisRepBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/repartitions/{id}/eleves/{eleve}/avis"),
            corps(b)?,
        )
        .await
    }

    pub async fn rep_souhaits(
        &self,
        id: Uuid,
        eleve: Uuid,
        b: &SouhaitsRepBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/repartitions/{id}/eleves/{eleve}/souhaits"),
            corps(b)?,
        )
        .await
    }

    pub async fn rep_placer(
        &self,
        id: Uuid,
        eleve: Uuid,
        b: &PlacerRepBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/repartitions/{id}/eleves/{eleve}/classe"),
            corps(b)?,
        )
        .await
    }

    pub async fn rep_prete(&self, id: Uuid, classe: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/repartitions/{id}/classes/{classe}/prete"),
            None,
        )
        .await
    }

    pub async fn rep_calculer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/repartitions/{id}/calculer"), None)
            .await
    }

    pub async fn rep_publier(&self, id: Uuid, b: &PublierRepBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/repartitions/{id}/publier"),
            corps(b)?,
        )
        .await
    }
}
