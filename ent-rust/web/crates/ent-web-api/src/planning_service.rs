//! Planning de service des personnels : routes `/planning/*` d'`ent-api`.

use chrono::NaiveDate;
use ent_types::personnels_planning::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps(v: serde_json::Value) -> Option<serde_json::Value> {
    Some(v)
}

impl ApiClient {
    pub async fn planning_moi(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ServiceJourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/planning/moi?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn planning_jour(&self, date: NaiveDate) -> Result<PlanningJourDto, ApiError> {
        self.appel(Methode::Get, &format!("/planning/jour?date={date}"), None)
            .await
    }

    pub async fn planning_attendus(&self, date: NaiveDate) -> Result<Vec<AttenduDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/planning/attendus?date={date}"),
            None,
        )
        .await
    }

    pub async fn planning_postes(&self) -> Result<Vec<PosteDto>, ApiError> {
        self.appel(Methode::Get, "/planning/postes", None).await
    }

    pub async fn planning_compteurs(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CompteurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/planning/compteurs?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn planning_echanges(&self) -> Result<Vec<EchangeDto>, ApiError> {
        self.appel(Methode::Get, "/planning/echanges", None).await
    }

    /// `action` : `acceptation`, `refus`, `annulation`, `validation` ou `rejet`.
    pub async fn planning_echange_agir(
        &self,
        id: Uuid,
        action: &str,
    ) -> Result<EchangeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/planning/echanges/{id}/{action}"),
            None,
        )
        .await
    }

    pub async fn planning_echange_demander(
        &self,
        receveur: Uuid,
        poste_cede: Uuid,
        jour_cede: NaiveDate,
    ) -> Result<EchangeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/planning/echanges",
            corps(serde_json::json!({
                "receveur_agent_id": receveur,
                "poste_cede_id": poste_cede,
                "jour_cede": jour_cede,
            })),
        )
        .await
    }

    pub async fn planning_poste_creer(&self, b: serde_json::Value) -> Result<PosteDto, ApiError> {
        self.appel(Methode::Post, "/planning/postes", corps(b))
            .await
    }

    pub async fn planning_poste_fermer(
        &self,
        id: Uuid,
        ferme_le: NaiveDate,
    ) -> Result<PosteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/planning/postes/{id}/fermeture"),
            corps(serde_json::json!({ "ferme_le": ferme_le })),
        )
        .await
    }

    pub async fn planning_regle_poser(
        &self,
        agent: Uuid,
        poste: Uuid,
        du: NaiveDate,
        au: Option<NaiveDate>,
    ) -> Result<RegleDto, ApiError> {
        self.appel(
            Methode::Post,
            "/planning/regles",
            corps(serde_json::json!({
                "agent_id": agent, "poste_id": poste, "du": du, "au": au,
            })),
        )
        .await
    }

    pub async fn planning_regles(&self) -> Result<Vec<RegleSuivieDto>, ApiError> {
        self.appel(Methode::Get, "/planning/regles", None).await
    }

    /// `au` : dernier jour tenu ; sans date, l'affectation est annulée en entier.
    pub async fn planning_regle_finir(
        &self,
        id: Uuid,
        au: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/planning/regles/{id}/annulation"),
            corps(serde_json::json!({ "au": au })),
        )
        .await
    }

    /// `nature` : `ajout` ou `retrait`.
    pub async fn planning_exception_poser(
        &self,
        agent: Uuid,
        poste: Uuid,
        jour: NaiveDate,
        nature: &str,
        motif_code: &str,
    ) -> Result<Option<ExceptionDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/planning/exceptions",
            corps(serde_json::json!({
                "agent_id": agent, "poste_id": poste, "jour": jour,
                "nature": nature, "motif_code": motif_code,
            })),
        )
        .await
    }
}
