//! Discipline (socle 13, lot D4) : exécution des sanctions, responsabilisation, sursis, suspension conservatoire de
//! l'accès, accueil des exclus de la classe, liste du jour et remise contrôlée. Routes de
//! `ent-api/src/discipline_d4.rs` ; types d'`ent-types::discipline_d4`. Les droits (`discipline.execution.suivre`,
//! `discipline.eleves.remettre`…), les délais et les refus sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::discipline_d4::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /discipline/structures` : annuaire des structures partenaires.
    pub async fn discipline_structures(&self) -> Result<Vec<StructureDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/structures", None)
            .await
    }

    /// `POST /discipline/structures`.
    pub async fn discipline_enregistrer_structure(
        &self,
        b: &StructureBody,
    ) -> Result<StructureDto, ApiError> {
        self.appel(Methode::Post, "/discipline/structures", corps(b)?)
            .await
    }

    /// `POST /discipline/structures/{id}/retirer`.
    pub async fn discipline_retirer_structure(&self, id: Uuid) -> Result<StructureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/structures/{id}/retirer"),
            None,
        )
        .await
    }

    /// `GET /discipline/execution` : la file « à suivre ».
    pub async fn discipline_execution_a_suivre(&self) -> Result<ExecutionASuivreDto, ApiError> {
        self.appel(Methode::Get, "/discipline/execution", None)
            .await
    }

    /// `GET /discipline/execution/etats-attendus?jour=`.
    pub async fn discipline_etats_attendus(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<EtatDuJourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/execution/etats-attendus?jour={jour}"),
            None,
        )
        .await
    }

    /// `GET /discipline/sanctions/{id}/execution`.
    pub async fn discipline_execution(&self, sanction: Uuid) -> Result<ExecutionDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/sanctions/{sanction}/execution"),
            None,
        )
        .await
    }

    /// `POST /discipline/sanctions/{id}/responsabilisations`.
    pub async fn discipline_prevoir_responsabilisation(
        &self,
        sanction: Uuid,
        b: &PrevoirResponsabilisationBody,
    ) -> Result<ResponsabilisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/sanctions/{sanction}/responsabilisations"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/responsabilisations/{id}/gestes`.
    pub async fn discipline_geste_responsabilisation(
        &self,
        id: Uuid,
        b: &GesteResponsabilisationBody,
    ) -> Result<ResponsabilisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/responsabilisations/{id}/gestes"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/sanctions/{id}/alternative`.
    pub async fn discipline_issue_alternative(
        &self,
        sanction: Uuid,
        b: &IssueAlternativeBody,
    ) -> Result<ExecutionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/sanctions/{sanction}/alternative"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/sanctions/{id}/revocation`.
    pub async fn discipline_revoquer_sursis(
        &self,
        sanction: Uuid,
        b: &RevocationBody,
    ) -> Result<ExecutionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/sanctions/{sanction}/revocation"),
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/suspensions` : les suspensions encore en cours (direction).
    pub async fn discipline_suspensions(&self) -> Result<Vec<SuspensionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/suspensions", None)
            .await
    }

    /// `POST /discipline/suspensions`.
    pub async fn discipline_suspendre_acces(
        &self,
        b: &SuspensionBody,
    ) -> Result<SuspensionDto, ApiError> {
        self.appel(Methode::Post, "/discipline/suspensions", corps(b)?)
            .await
    }

    /// `POST /discipline/suspensions/{id}` : saisine du DASEN ou levée.
    pub async fn discipline_geste_suspension(
        &self,
        id: Uuid,
        b: &GesteSuspensionBody,
    ) -> Result<SuspensionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suspensions/{id}"),
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/accueil/seances?du=&au=`.
    pub async fn discipline_seances_accueil(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceAccueilDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/accueil/seances?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /discipline/accueil/seances`.
    pub async fn discipline_creer_seance_accueil(
        &self,
        b: &SeanceAccueilBody,
    ) -> Result<SeanceAccueilDto, ApiError> {
        self.appel(Methode::Post, "/discipline/accueil/seances", corps(b)?)
            .await
    }

    /// `GET /discipline/accueil/seances/{id}`.
    pub async fn discipline_liste_accueil(&self, id: Uuid) -> Result<ListeAccueilDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/accueil/seances/{id}"),
            None,
        )
        .await
    }

    /// `POST /discipline/accueil/seances/{id}/eleves`.
    pub async fn discipline_affecter_accueil(
        &self,
        seance: Uuid,
        b: &AffectationAccueilBody,
    ) -> Result<ListeAccueilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/accueil/seances/{seance}/eleves"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/accueil/{id}/pointer`.
    pub async fn discipline_pointer_accueil(
        &self,
        ligne: Uuid,
        b: &PointageAccueilBody,
    ) -> Result<ListeAccueilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/accueil/{ligne}/pointer"),
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/accueil/liste-du-jour` : noms et classes seulement, jamais de motif.
    pub async fn discipline_liste_du_jour(&self) -> Result<ListeDuJourDto, ApiError> {
        self.appel(Methode::Get, "/discipline/accueil/liste-du-jour", None)
            .await
    }

    /// `POST /discipline/remises` : remise contrôlée d'un élève.
    pub async fn discipline_remettre_eleve(
        &self,
        b: &RemiseEleveBody,
    ) -> Result<RemiseEleveDto, ApiError> {
        self.appel(Methode::Post, "/discipline/remises", corps(b)?)
            .await
    }
}
