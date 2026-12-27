//! Inclusion (socle 35) : réunions d'équipe, accompagnants et reprise de l'ancien suivi. Routes `/inclusion/…` d'`ent-api`
//! (`inclusion_in4a`, `inclusion_in5a`, `inclusion_reprise`).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct AgentProposable {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FamilleConvocable {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CandidatsInclusion {
    pub agents: Vec<AgentProposable>,
    pub famille: Vec<FamilleConvocable>,
    pub eleve_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConvoqueInclusion {
    pub id: Uuid,
    pub qualite: String,
    pub libelle: Option<String>,
    pub present: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DecisionInclusion {
    pub decision: String,
    pub mesure_libelle: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReunionInclusion {
    pub id: Uuid,
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
    pub diffuse_le: Option<DateTime<Utc>>,
    pub convoques: Vec<ConvoqueInclusion>,
    pub decisions: Vec<DecisionInclusion>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CompteRenduInclusion {
    pub le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlageInclusion {
    pub nature: String,
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AccompagnementInclusion {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub agent_nom: String,
    pub type_accompagnement: String,
    pub minutes_notifiees: i32,
    pub du: NaiveDate,
    pub plages: Vec<PlageInclusion>,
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
    pub async fn inclusion_candidats(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<CandidatsInclusion, ApiError> {
        let q = eleve.map(|e| format!("?eleve={e}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("/inclusion/candidats{q}"), None)
            .await
    }

    pub async fn inclusion_reunions(&self, eleve: Uuid) -> Result<Vec<ReunionInclusion>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_reunion_planifier(
        &self,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/inclusion/reunions", Some(corps))
            .await?;
        Ok(())
    }

    /// `report`, `convoques` ou `tenue` : la réponse est la réunion, ignorée (l'écran recharge).
    pub async fn inclusion_reunion_geste(
        &self,
        id: Uuid,
        geste: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/{geste}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_reunion_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/reunions/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn inclusion_reunion_deconvoquer(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inclusion/reunions/{id}/convoques/{participant}"),
            None,
        )
        .await
    }

    pub async fn inclusion_reunion_diffuser(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/reunions/{id}/diffusion"),
            None,
        )
        .await
    }

    /// Chaque lecture est tracée par le serveur : à la demande seulement.
    pub async fn inclusion_comptes_rendus(
        &self,
        id: Uuid,
    ) -> Result<Vec<CompteRenduInclusion>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions/{id}/comptes-rendus"),
            None,
        )
        .await
    }

    pub async fn inclusion_accompagnements(
        &self,
    ) -> Result<Vec<AccompagnementInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/accompagnements", None)
            .await
    }

    pub async fn inclusion_accompagnement_affecter(
        &self,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/inclusion/accompagnements", Some(corps))
            .await?;
        Ok(())
    }

    /// `plages` ou `fin`.
    pub async fn inclusion_accompagnement_geste(
        &self,
        id: Uuid,
        geste: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/accompagnements/{id}/{geste}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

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
