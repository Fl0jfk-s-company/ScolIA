//! Missions du personnel (socle 6, lot P4) : routes `/personnels/missions…` et `/personnels/moi/missions`
//! d'`ent-api`, inchangées. Lecture pour le personnel concerné, écriture avec `missions.gerer` (décidé par le
//! serveur) ; types d'`ent-types::personnels_missions`.

use chrono::NaiveDate;
use ent_types::personnels_missions::{
    LotMissionsDto, MissionDto, NommerMissionBody, NommerPpLotBody, TableauPpDto, TypeMissionDto,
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
