//! Habilitations et arrivées : routes `/personnels/habilitations` et `/personnels/arrivees` d'`ent-api`.

use ent_types::personnels::{QualificationBody, QualificationDto};
use ent_types::personnels_suivi::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn habilitations(&self) -> Result<Vec<HabilitationDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/habilitations", None)
            .await
    }

    pub async fn qualification_ajouter(
        &self,
        agent: Uuid,
        b: &QualificationBody,
    ) -> Result<QualificationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/qualifications"),
            corps(b)?,
        )
        .await
    }

    pub async fn qualification_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/qualifications/{id}/annuler"),
            None,
        )
        .await
    }

    pub async fn arrivees(&self) -> Result<ArriveesDto, ApiError> {
        self.appel(Methode::Get, "/personnels/arrivees", None).await
    }

    pub async fn arrivee_point_ajouter(
        &self,
        b: &PointArriveeBody,
    ) -> Result<ArriveesDto, ApiError> {
        self.appel(Methode::Post, "/personnels/arrivees/points", corps(b)?)
            .await
    }

    pub async fn arrivee_point_retirer(&self, id: Uuid) -> Result<ArriveesDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/personnels/arrivees/points/{id}"),
            None,
        )
        .await
    }

    pub async fn arrivee_cocher(
        &self,
        agent: Uuid,
        b: &CocherArriveeBody,
    ) -> Result<ArriveesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/arrivees/{agent}"),
            corps(b)?,
        )
        .await
    }
}
