//! Enseignements transversaux : routes `/transversaux` d'`ent-api`.

use ent_types::transversaux::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Invalide(e.to_string()))
}

impl ApiClient {
    pub async fn transversaux(&self) -> Result<EcranTransversauxDto, ApiError> {
        self.appel(Methode::Get, "/transversaux", None).await
    }

    pub async fn trv_installer(&self) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/transversaux/programme", None)
            .await
    }

    pub async fn trv_domaine(&self, id: Option<Uuid>, b: &DomaineTrvBody) -> Result<(), ApiError> {
        match id {
            Some(id) => {
                self.appel(
                    Methode::Put,
                    &format!("/transversaux/domaines/{id}"),
                    corps(b)?,
                )
                .await
            }
            None => {
                self.appel(Methode::Post, "/transversaux/domaines", corps(b)?)
                    .await
            }
        }
    }

    pub async fn trv_seance(&self, id: Option<Uuid>, b: &SeanceTrvBody) -> Result<(), ApiError> {
        match id {
            Some(id) => {
                self.appel(
                    Methode::Put,
                    &format!("/transversaux/seances/{id}"),
                    corps(b)?,
                )
                .await
            }
            None => {
                self.appel(Methode::Post, "/transversaux/seances", corps(b)?)
                    .await
            }
        }
    }

    pub async fn trv_retirer_seance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/transversaux/seances/{id}"),
            None,
        )
        .await
    }

    pub async fn trv_positionner(&self, b: &PositionnerBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/transversaux/positionnements", corps(b)?)
            .await
    }

    pub async fn trv_modifier(
        &self,
        id: Uuid,
        b: &ModifierPositionnementBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/transversaux/positionnements/{id}"),
            corps(b)?,
        )
        .await
    }

    pub async fn trv_decider(&self, id: Uuid, b: &DecisionTrvBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/transversaux/positionnements/{id}/decision"),
            corps(b)?,
        )
        .await
    }

    pub async fn trv_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/transversaux/positionnements/{id}"),
            None,
        )
        .await
    }
}
