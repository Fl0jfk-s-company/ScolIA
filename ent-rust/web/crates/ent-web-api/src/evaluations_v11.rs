//! Évaluations, lot V11 « alertes précoces » (socle 21), partie déterministe : routes `/eva/v11/*` d'`ent-api`, types
//! d'`ent-types::evaluations_v11`. Une alerte dit pourquoi (les faits) ; aucune conséquence automatique ; jamais servie
//! à une famille ni à un élève. Droits et refus sont ceux du serveur.

use ent_types::evaluations_v11::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /eva/v11/reglage-alertes?annee=`.
    pub async fn eva11_reglage(&self, annee: Uuid) -> Result<ReglageAlertesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v11/reglage-alertes?annee={annee}"),
            None,
        )
        .await
    }

    /// `PUT /eva/v11/reglage-alertes` (direction).
    pub async fn eva11_definir_reglage(
        &self,
        b: &DefinirReglageAlertesBody,
    ) -> Result<ReglageAlertesDto, ApiError> {
        self.appel(Methode::Put, "/eva/v11/reglage-alertes", corps(b)?)
            .await
    }

    /// `GET /eva/v11/classes/{id}/alertes?periode=`.
    pub async fn eva11_alertes_classe(
        &self,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<AlertesClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v11/classes/{classe}/alertes?periode={periode}"),
            None,
        )
        .await
    }

    /// `GET /eva/v11/cours/{id}/alertes?periode=`.
    pub async fn eva11_alertes_cours(
        &self,
        cours: Uuid,
        periode: Uuid,
    ) -> Result<AlertesCoursDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v11/cours/{cours}/alertes?periode={periode}"),
            None,
        )
        .await
    }

    /// `GET /eva/v11/eleves/{id}/changements?periode=`.
    pub async fn eva11_changements(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<ChangementsEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v11/eleves/{eleve}/changements?periode={periode}"),
            None,
        )
        .await
    }

    /// `GET /eva/v11/eleves/{id}/suites?periode=`.
    pub async fn eva11_suites(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<Vec<SuiteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v11/eleves/{eleve}/suites?periode={periode}"),
            None,
        )
        .await
    }

    /// `POST /eva/v11/eleves/{id}/suites` : la suite humaine donnée à une situation.
    pub async fn eva11_poser_suite(
        &self,
        eleve: Uuid,
        b: &PoserSuiteBody,
    ) -> Result<SuiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v11/eleves/{eleve}/suites"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v11/ia/exclusions` : ce que l'IA ne fait pas, et pourquoi.
    pub async fn eva11_exclusions_ia(&self) -> Result<Vec<ExclusionIaDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v11/ia/exclusions", None)
            .await
    }

    /// `GET /eva/v11/consultations` (journal, direction).
    pub async fn eva11_consultations(&self) -> Result<Vec<ConsultationAlerteDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v11/consultations", None)
            .await
    }
}
