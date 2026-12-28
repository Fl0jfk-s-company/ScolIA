//! Reprise de l'ancien suivi d'accompagnement (socle 34 S12). Routes `/inclusion/reprise` d'`ent-api`.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct AgentProposable {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DispositifAReprendre {
    pub nom: String,
    pub prenom: String,
    pub kind: String,
    pub date_revision: Option<NaiveDate>,
    pub dossier_existant: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AeshAReprendre {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub aesh_nom: String,
    pub heures_hebdo: Option<i16>,
    pub date_fin: Option<NaiveDate>,
    pub agent_propose: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReunionAReprendre {
    pub nom: String,
    pub prenom: String,
    pub date_reunion: NaiveDate,
    pub statut: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ApercuReprise {
    pub dispositifs: Vec<DispositifAReprendre>,
    pub aesh: Vec<AeshAReprendre>,
    pub reunions: Vec<ReunionAReprendre>,
    pub non_couverts: i64,
    pub agents: Vec<AgentProposable>,
    pub empreinte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RepriseFaite {
    pub dossiers: i64,
    pub aesh: i64,
    pub reunions: i64,
}

impl ApiClient {
    pub async fn inclusion_reprise_apercu(&self) -> Result<ApercuReprise, ApiError> {
        self.appel(Methode::Get, "/inclusion/reprise", None).await
    }

    pub async fn inclusion_reprise_appliquer(
        &self,
        corps: serde_json::Value,
    ) -> Result<RepriseFaite, ApiError> {
        self.appel(Methode::Post, "/inclusion/reprise", Some(corps))
            .await
    }
}
