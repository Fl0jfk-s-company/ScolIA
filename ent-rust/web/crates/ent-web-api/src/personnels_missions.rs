//! Missions du personnel (socle 6, lot P4) : routes `/personnels/missions…` et `/personnels/moi/missions`
//! d'`ent-api`, inchangées. Lecture pour le personnel concerné, écriture avec `missions.gerer` (décidé par le
//! serveur) ; types d'`ent-types::personnels_missions`.

use chrono::NaiveDate;
use ent_types::personnels_delegations::DelegationObjetDto;
use ent_types::personnels_missions::{
    ExplicationAccesDto, LotMissionsDto, MissionDto, NommerMissionBody, NommerPpLotBody,
    ReconductionDto, ReconduireMissionsBody, SimulationDto, TableauPpDto, TypeMissionDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/missions` : missions actives aujourd'hui, ou tout l'historique.
    pub async fn missions_personnel(
        &self,
        avec_historique: bool,
    ) -> Result<Vec<MissionDto>, ApiError> {
        let chemin = if avec_historique {
            "/personnels/missions?avec_historique=true"
        } else {
            "/personnels/missions"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `GET /personnels/moi/missions` : les missions de la personne connectée.
    pub async fn mes_missions_personnel(&self) -> Result<Vec<MissionDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/moi/missions", None)
            .await
    }

    /// `POST /personnels/missions/{id}/terminer` : fin à la date donnée, le rôle appliqué au périmètre prend fin avec.
    pub async fn terminer_mission(&self, id: Uuid, au: NaiveDate) -> Result<MissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/missions/{id}/terminer"),
            Some(json!({ "au": au })),
        )
        .await
    }

    /// `POST /personnels/missions/{id}/annuler` : correction d'une nomination faite par erreur.
    pub async fn annuler_mission(&self, id: Uuid) -> Result<MissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/missions/{id}/annuler"),
            None,
        )
        .await
    }

    /// `POST /personnels/missions/{id}/transferer` : fin la veille, nouvelle mission le jour dit, même périmètre.
    pub async fn transferer_mission(
        &self,
        id: Uuid,
        agent: Uuid,
        le: NaiveDate,
    ) -> Result<MissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/missions/{id}/transferer"),
            Some(json!({ "agent_id": agent, "le": le })),
        )
        .await
    }

    /// `POST /personnels/missions/simuler` (PRS-102) : ce que la mission ouvrirait, rien n'est écrit.
    pub async fn simuler_mission(
        &self,
        corps: &NommerMissionBody,
    ) -> Result<SimulationDto, ApiError> {
        let v = serde_json::to_value(corps)
            .map_err(|_| ApiError::Decodage("requête illisible".into()))?;
        self.appel(Methode::Post, "/personnels/missions/simuler", Some(v))
            .await
    }

    /// `POST /personnels/missions/reconduire` (PRS-65) : proposition, ou application.
    pub async fn reconduire_missions(
        &self,
        corps: &ReconduireMissionsBody,
    ) -> Result<ReconductionDto, ApiError> {
        let v = serde_json::to_value(corps)
            .map_err(|_| ApiError::Decodage("requête illisible".into()))?;
        self.appel(Methode::Post, "/personnels/missions/reconduire", Some(v))
            .await
    }

    /// `GET /personnels/acces/expliquer` (PRS-101) : pourquoi cet agent voit cet élève. Consultation tracée.
    pub async fn expliquer_acces(
        &self,
        agent: Uuid,
        eleve: Uuid,
    ) -> Result<ExplicationAccesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/acces/expliquer?agent_id={agent}&eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /personnels/delegations/mission` (PRS-80) : confier SA mission jusqu'à une date.
    pub async fn deleguer_mission(
        &self,
        mission: Uuid,
        delegataire: Uuid,
        au: NaiveDate,
    ) -> Result<DelegationObjetDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/delegations/mission",
            Some(json!({ "mission_id": mission, "delegataire_agent_id": delegataire, "au": au })),
        )
        .await
    }

    /// `GET /personnels/missions/types` : types de mission de l'établissement (fournis et propres).
    pub async fn types_mission(&self) -> Result<Vec<TypeMissionDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/missions/types", None)
            .await
    }

    /// `POST /personnels/missions` : nomination (`missions.gerer`). Éligibilité et rôle appliqué : décidés par le serveur.
    pub async fn nommer_mission(&self, corps: &NommerMissionBody) -> Result<MissionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/missions",
            serde_json::to_value(corps).ok(),
        )
        .await
    }

    /// `GET /personnels/missions/professeurs-principaux` : classes, professeurs principaux en cours, candidats.
    pub async fn tableau_pp(&self) -> Result<TableauPpDto, ApiError> {
        self.appel(
            Methode::Get,
            "/personnels/missions/professeurs-principaux",
            None,
        )
        .await
    }

    /// `POST /personnels/missions/professeurs-principaux` : nominations en lot (`missions.gerer`).
    pub async fn nommer_pp_lot(&self, corps: &NommerPpLotBody) -> Result<LotMissionsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/missions/professeurs-principaux",
            serde_json::to_value(corps).ok(),
        )
        .await
    }
}
