//! Internat (socle 41, lot I4) : sorties de groupe (création, soumission, décision, annulation, invitations, départ,
//! retour, clôture). Routes d'`ent-api/src/internat_vie.rs`. Le serveur décide des droits, des accords des titulaires
//! et de qui peut partir ; l'écran ne calcule rien.

use chrono::NaiveDate;
use ent_types::internat_vie::{
    AnnulationGroupeDto, AppelGroupeDto, ClotureGroupeDto, DecisionGroupeDto, ElevesAjoutDto,
    ResultatAppelDto, SortieGroupeDto, SortieGroupeResumeDto, SortieGroupeSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/sorties-groupe?du=&au=`.
    pub async fn internat_groupes(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SortieGroupeResumeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/sorties-groupe?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /internat/sorties-groupe/{id}`.
    pub async fn internat_groupe(&self, id: Uuid) -> Result<SortieGroupeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/sorties-groupe/{id}"),
            None,
        )
        .await
    }

    /// `POST /internat/sorties-groupe` : crée un brouillon.
    pub async fn internat_creer_groupe(
        &self,
        saisie: &SortieGroupeSaisieDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/sorties-groupe",
            Some(corps(saisie)?),
        )
        .await
    }

    async fn geste_groupe<T: serde::de::DeserializeOwned>(
        &self,
        id: Uuid,
        suite: &str,
        c: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties-groupe/{id}/{suite}"),
            c,
        )
        .await
    }

    /// `POST …/soumission` : soumet à la direction.
    pub async fn internat_soumettre_groupe(&self, id: Uuid) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "soumission", None).await
    }

    /// `POST …/decision` : la direction accepte ou refuse (motif codé).
    pub async fn internat_decider_groupe(
        &self,
        id: Uuid,
        d: &DecisionGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "decision", Some(corps(d)?)).await
    }

    /// `POST …/annulation` : annule (motif codé).
    pub async fn internat_annuler_groupe(
        &self,
        id: Uuid,
        a: &AnnulationGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "annulation", Some(corps(a)?)).await
    }

    /// `POST …/eleves` : invite des élèves (une demande d'accord part aux titulaires).
    pub async fn internat_inviter_groupe(
        &self,
        id: Uuid,
        e: &ElevesAjoutDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "eleves", Some(corps(e)?)).await
    }

    /// `POST …/depart` : appel de départ.
    pub async fn internat_depart_groupe(
        &self,
        id: Uuid,
        a: &AppelGroupeDto,
    ) -> Result<Vec<ResultatAppelDto>, ApiError> {
        self.geste_groupe(id, "depart", Some(corps(a)?)).await
    }

    /// `POST …/retour` : appel de retour.
    pub async fn internat_retour_groupe(
        &self,
        id: Uuid,
        a: &AppelGroupeDto,
    ) -> Result<Vec<ResultatAppelDto>, ApiError> {
        self.geste_groupe(id, "retour", Some(corps(a)?)).await
    }

    /// `POST …/cloture` : clôt avec un bilan codé.
    pub async fn internat_clore_groupe(
        &self,
        id: Uuid,
        c: &ClotureGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "cloture", Some(corps(c)?)).await
    }
}
