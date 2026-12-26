//! Discipline (socle 13, lot D2) : punitions et retenues. Routes `/discipline/punitions*` et
//! `/discipline/retenues*` d'`ent-api/src/discipline_d2.rs` ; types d'`ent-types::discipline_d2`. Les droits
//! (`punitions.donner`, `discipline.retenues.gerer`), le motif écrit pour la famille, le préavis et les transitions
//! d'état sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::discipline_d2::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /discipline/punitions/types` : le catalogue de l'établissement.
    pub async fn discipline_types_punition(&self) -> Result<Vec<TypePunitionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/types", None)
            .await
    }

    /// `POST /discipline/punitions` : donner une punition (une par élève).
    pub async fn discipline_donner_punitions(
        &self,
        b: &DonnerPunitionsBody,
    ) -> Result<Vec<PunitionDonneeDto>, ApiError> {
        self.appel(Methode::Post, "/discipline/punitions", corps(b)?)
            .await
    }

    /// `GET /discipline/punitions/miennes` : les punitions que j'ai données.
    pub async fn discipline_mes_punitions(&self) -> Result<Vec<PunitionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/miennes", None)
            .await
    }

    /// `GET /discipline/punitions/a-suivre` (vie scolaire).
    pub async fn discipline_punitions_a_suivre(&self) -> Result<Vec<PunitionASuivreDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/a-suivre", None)
            .await
    }

    /// `POST /discipline/punitions/{id}/effectuee`.
    pub async fn discipline_punition_effectuee(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/effectuee"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/punitions/{id}/annuler` (`lever` : `/lever`), avec le motif écrit.
    pub async fn discipline_annuler_ou_lever_punition(
        &self,
        id: Uuid,
        lever: bool,
        motif: &str,
    ) -> Result<(), ApiError> {
        let action = if lever { "lever" } else { "annuler" };
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/{action}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /discipline/punitions/{id}/retenue` : affecter à une séance ; `preavis_court` accepte explicitement
    /// un préavis de moins de deux jours ouvrés (tracé).
    pub async fn discipline_affecter_retenue(
        &self,
        id: Uuid,
        seance: Uuid,
        preavis_court: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/retenue"),
            Some(json!({ "seance_id": seance, "preavis_court": preavis_court })),
        )
        .await
    }

    /// `GET /discipline/retenues/seances?du=&au=` : le planning.
    pub async fn discipline_planning_retenues(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceRetenueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/retenues/seances?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /discipline/retenues/seances` : une séance ponctuelle.
    pub async fn discipline_creer_seance_retenue(
        &self,
        b: &NouvelleSeanceRetenueBody,
    ) -> Result<SeanceRetenueDto, ApiError> {
        self.appel(Methode::Post, "/discipline/retenues/seances", corps(b)?)
            .await
    }

    /// `GET /discipline/retenues/gabarits` : les retenues de chaque semaine.
    pub async fn discipline_gabarits_retenue(&self) -> Result<Vec<GabaritRetenueDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/retenues/gabarits", None)
            .await
    }

    /// `POST /discipline/retenues/gabarits`.
    pub async fn discipline_creer_gabarit_retenue(
        &self,
        b: &NouveauGabaritRetenueBody,
    ) -> Result<GabaritRetenueDto, ApiError> {
        self.appel(Methode::Post, "/discipline/retenues/gabarits", corps(b)?)
            .await
    }

    /// `POST /discipline/retenues/gabarits/{id}/actif`.
    pub async fn discipline_activer_gabarit_retenue(
        &self,
        id: Uuid,
        actif: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/gabarits/{id}/actif"),
            Some(json!({ "actif": actif })),
        )
        .await
    }

    /// `POST /discipline/retenues/generer` : les séances des modèles actifs sur la période.
    pub async fn discipline_generer_seances_retenue(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<BilanGenerationRetenueDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/retenues/generer",
            Some(json!({ "du": du, "au": au })),
        )
        .await
    }

    /// `GET /discipline/retenues/seances/{id}` : la liste du surveillant, sans motif ni donneur.
    pub async fn discipline_liste_retenue(&self, id: Uuid) -> Result<ListeRetenueDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/retenues/seances/{id}"),
            None,
        )
        .await
    }

    /// `POST /discipline/retenues/seances/{id}/pointer` : présence et travail rendu.
    pub async fn discipline_pointer_retenue(
        &self,
        id: Uuid,
        lignes: &[PointageBody],
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/retenues/seances/{id}/pointer"),
                Some(json!({ "lignes": lignes })),
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/retenues/seances/{id}/clore`.
    pub async fn discipline_clore_seance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/seances/{id}/clore"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/retenues/seances/{id}/annuler` : motif, et séance de report (sinon « à planifier »).
    pub async fn discipline_annuler_seance(
        &self,
        id: Uuid,
        motif: &str,
        report_vers: Option<Uuid>,
    ) -> Result<BilanReportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/seances/{id}/annuler"),
            Some(json!({ "motif": motif, "report_vers": report_vers })),
        )
        .await
    }
}
