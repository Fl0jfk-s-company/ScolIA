//! Évaluations, lot V10 « pilotage et statistiques » (socle 21) : évaluations communes, comparaison entre groupes,
//! statistiques de période, natures, harmonisation, charge, retards de publication, journal des consultations.
//! Routes `/eva/v10/*` d'`ent-api/src/evaluations_v10.rs` ; types d'`ent-types::evaluations_v10`. Les droits (direction
//! reconnue à `periodes.verrouiller`, professeur limité à ses groupes) et l'anonymat sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::evaluations_v10::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /eva/v10/communes`.
    pub async fn eva10_communes(&self) -> Result<Vec<CommuneDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v10/communes", None).await
    }

    /// `POST /eva/v10/communes` (direction).
    pub async fn eva10_creer_commune(&self, b: &CreerCommuneBody) -> Result<CommuneDto, ApiError> {
        self.appel(Methode::Post, "/eva/v10/communes", corps(b)?)
            .await
    }

    /// `GET /eva/v10/communes/{id}`.
    pub async fn eva10_commune(&self, id: Uuid) -> Result<CommuneDto, ApiError> {
        self.appel(Methode::Get, &format!("/eva/v10/communes/{id}"), None)
            .await
    }

    /// `GET /eva/v10/communes/{id}/candidates` : les évaluations qu'on peut encore rattacher (direction).
    pub async fn eva10_candidates(&self, id: Uuid) -> Result<Vec<CommuneEvaluationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/communes/{id}/candidates"),
            None,
        )
        .await
    }

    /// `POST /eva/v10/communes/{id}/rattacher` (tout ou rien).
    pub async fn eva10_rattacher(
        &self,
        id: Uuid,
        evaluations: Vec<Uuid>,
    ) -> Result<CommuneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v10/communes/{id}/rattacher"),
            corps(&EvaluationsBody { evaluations })?,
        )
        .await
    }

    /// `POST /eva/v10/communes/{id}/detacher`.
    pub async fn eva10_detacher(
        &self,
        id: Uuid,
        evaluations: Vec<Uuid>,
    ) -> Result<CommuneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v10/communes/{id}/detacher"),
            corps(&EvaluationsBody { evaluations })?,
        )
        .await
    }

    /// `GET /eva/v10/communes/{id}/comparaison` : journalisée (R-V44).
    pub async fn eva10_comparaison(&self, id: Uuid) -> Result<ComparaisonCommuneDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/communes/{id}/comparaison"),
            None,
        )
        .await
    }

    /// `GET /eva/v10/communes/{id}/ecarts-examen` (direction) : journalisée.
    pub async fn eva10_ecarts_examen(&self, id: Uuid) -> Result<EcartsExamenDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/communes/{id}/ecarts-examen"),
            None,
        )
        .await
    }

    /// `GET /eva/v10/periodes/{id}/statistiques?axe=` : journalisée.
    pub async fn eva10_statistiques(
        &self,
        periode: Uuid,
        axe: AxeStatistiques,
    ) -> Result<StatistiquesPeriodeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/eva/v10/periodes/{periode}/statistiques?axe={}",
                axe.as_str()
            ),
            None,
        )
        .await
    }

    /// `GET /eva/v10/periodes/{id}/natures` (direction) : journalisée.
    pub async fn eva10_natures(&self, periode: Uuid) -> Result<RepartitionNaturesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/periodes/{periode}/natures"),
            None,
        )
        .await
    }

    /// `GET /eva/v10/periodes/{id}/niveaux/{niveau}/harmonisation` (direction) : journalisée.
    pub async fn eva10_harmonisation(
        &self,
        periode: Uuid,
        niveau: Uuid,
    ) -> Result<HarmonisationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/periodes/{periode}/niveaux/{niveau}/harmonisation"),
            None,
        )
        .await
    }

    /// `GET /eva/v10/classes/{id}/charge?du=&au=` : charge d'évaluations, sans note.
    pub async fn eva10_charge(
        &self,
        classe: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ChargeClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v10/classes/{classe}/charge?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /eva/v10/non-publiees?delai_jours=` (direction).
    pub async fn eva10_non_publiees(
        &self,
        delai_jours: Option<i64>,
    ) -> Result<NonPublieesDto, ApiError> {
        let chemin = match delai_jours {
            Some(d) => format!("/eva/v10/non-publiees?delai_jours={d}"),
            None => "/eva/v10/non-publiees".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /eva/v10/consultations` (direction) : le journal des consultations de statistiques.
    pub async fn eva10_consultations(&self) -> Result<Vec<ConsultationDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v10/consultations", None)
            .await
    }
}
