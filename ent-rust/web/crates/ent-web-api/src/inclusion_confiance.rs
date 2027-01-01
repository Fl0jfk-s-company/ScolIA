//! Socle 35, IN9 (INC-304) : la personne de confiance, qui lit les convocations et les mesures.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct PersonneConfiance {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DelegationLecture {
    pub id: Uuid,
    pub nom: String,
    pub cree_le: DateTime<Utc>,
    pub fin: NaiveDate,
    pub nature_visible: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DelegationsEleve {
    pub active: bool,
    pub candidats: Vec<PersonneConfiance>,
    pub delegations: Vec<DelegationLecture>,
    pub fin_proposee: NaiveDate,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConvocationDeleguee {
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EleveDelegue {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub convocations: Vec<ConvocationDeleguee>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReglageDelegation {
    pub active: bool,
}

impl ApiClient {
    pub async fn inclusion_delegations(&self, eleve: Uuid) -> Result<DelegationsEleve, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/delegations?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_delegation_modifier(
        &self,
        id: Uuid,
        fin: NaiveDate,
        nature_visible: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/delegations/{id}/modifier"),
            Some(serde_json::json!({ "fin": fin, "nature_visible": nature_visible })),
        )
        .await
    }

    pub async fn inclusion_deleguer(
        &self,
        eleve: Uuid,
        personne: Uuid,
        fin: NaiveDate,
        nature_visible: bool,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/inclusion/delegations",
                Some(serde_json::json!({
                    "eleve_id": eleve, "user_id": personne, "fin": fin, "nature_visible": nature_visible
                })),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_delegation_revoquer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/delegations/{id}/revoquer"),
            None,
        )
        .await
    }

    pub async fn inclusion_delegations_recues(&self) -> Result<Vec<EleveDelegue>, ApiError> {
        self.appel(Methode::Get, "/inclusion/delegations/recues", None)
            .await
    }

    pub async fn inclusion_delegation_reglage(&self) -> Result<ReglageDelegation, ApiError> {
        self.appel(Methode::Get, "/inclusion/delegations/reglage", None)
            .await
    }

    pub async fn inclusion_delegation_regler(
        &self,
        active: bool,
    ) -> Result<ReglageDelegation, ApiError> {
        self.appel(
            Methode::Post,
            "/inclusion/delegations/reglage",
            Some(serde_json::json!({ "active": active })),
        )
        .await
    }
}
