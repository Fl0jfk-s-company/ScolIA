//! Discipline (socle 13, lot D3) : procédure disciplinaire. Routes `/discipline/procedures*` d'
//! `ent-api/src/discipline_d3.rs` ; types d'`ent-types::discipline_d3`. Les droits (`discipline.procedures.engager`,
//! `discipline.procedures.lire`), les délais, les obligations d'engagement et de saisine et les transitions d'état sont
//! décidés par le serveur.

use ent_types::discipline_d3::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /discipline/procedures` : les procédures en cours.
    pub async fn discipline_procedures_en_cours(
        &self,
    ) -> Result<Vec<ProcedureEnCoursDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/procedures", None)
            .await
    }

    /// `GET /discipline/procedures/engagements-dus`.
    pub async fn discipline_engagements_dus(&self) -> Result<Vec<EngagementDuDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/procedures/engagements-dus", None)
            .await
    }

    /// `GET /discipline/procedures/demandes`.
    pub async fn discipline_demandes_procedure(
        &self,
    ) -> Result<Vec<DemandeProcedureDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/procedures/demandes", None)
            .await
    }

    /// `POST /discipline/procedures/demandes`.
    pub async fn discipline_demander_procedure(
        &self,
        b: &DemanderProcedureBody,
    ) -> Result<DemandeProcedureDto, ApiError> {
        self.appel(Methode::Post, "/discipline/procedures/demandes", corps(b)?)
            .await
    }

    /// `POST /discipline/procedures/demandes/{id}/renoncer`.
    pub async fn discipline_renoncer_procedure(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<DemandeProcedureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/demandes/{id}/renoncer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /discipline/procedures` : engager la procédure.
    pub async fn discipline_engager_procedure(
        &self,
        b: &EngagerProcedureBody,
    ) -> Result<ProcedureEngageeDto, ApiError> {
        self.appel(Methode::Post, "/discipline/procedures", corps(b)?)
            .await
    }

    /// `GET /discipline/procedures/{id}` : le dossier.
    pub async fn discipline_procedure(&self, id: Uuid) -> Result<ProcedureDto, ApiError> {
        self.appel(Methode::Get, &format!("/discipline/procedures/{id}"), None)
            .await
    }

    /// `POST /discipline/procedures/{id}/terminer` : classer, abandonner, suspendre ou reprendre.
    pub async fn discipline_terminer_procedure(
        &self,
        id: Uuid,
        b: &TerminerBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/procedures/{id}/terminer"),
                corps(b)?,
            )
            .await?;
        Ok(())
    }
}

impl ApiClient {
    /// `POST /discipline/procedures/{id}/pieces`.
    pub async fn discipline_emettre_piece(
        &self,
        id: Uuid,
        b: &EmettrePieceBody,
    ) -> Result<PieceEmiseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/pieces"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/defense`.
    pub async fn discipline_enregistrer_defense(
        &self,
        id: Uuid,
        b: &DefenseBody,
    ) -> Result<DefenseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/defense"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/mesures`.
    pub async fn discipline_prononcer_mesure(
        &self,
        id: Uuid,
        b: &MesureBody,
    ) -> Result<MesureConservatoireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/mesures"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/mesures/{id}/lever`.
    pub async fn discipline_lever_mesure(
        &self,
        id: Uuid,
        b: &LeverMesureBody,
    ) -> Result<MesureConservatoireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/mesures/{id}/lever"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/decision`.
    pub async fn discipline_decider(
        &self,
        id: Uuid,
        b: &DecisionBody,
    ) -> Result<SanctionPrononceeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/decision"),
            corps(b)?,
        )
        .await
    }
}

impl ApiClient {
    /// `GET /discipline/exemplaires/a-suivre` : exemplaires dont la preuve de remise manque.
    pub async fn discipline_exemplaires_a_suivre(&self) -> Result<Vec<ExemplaireDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/exemplaires/a-suivre", None)
            .await
    }

    /// `POST /discipline/exemplaires/{id}/remise`.
    pub async fn discipline_enregistrer_remise(
        &self,
        id: Uuid,
        b: &RemiseBody,
    ) -> Result<ExemplaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/exemplaires/{id}/remise"),
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/saisines`.
    pub async fn discipline_saisines(&self) -> Result<Vec<DemandeSaisineDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/saisines", None).await
    }

    /// `POST /discipline/saisines/{id}/repondre`.
    pub async fn discipline_repondre_saisine(
        &self,
        id: Uuid,
        b: &ReponseSaisineBody,
    ) -> Result<DemandeSaisineDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/saisines/{id}/repondre"),
            corps(b)?,
        )
        .await
    }
}

impl ApiClient {
    /// `GET /eleves/{id}/discipline/procedures-famille`.
    pub async fn discipline_procedures_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ProcedureFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/discipline/procedures-famille"),
            None,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/famille/ouvrir` : ouvrir les pièces (confirmation par clé d'accès).
    pub async fn discipline_ouvrir_pieces(
        &self,
        id: Uuid,
    ) -> Result<ProcedureFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/famille/ouvrir"),
            None,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/observations`.
    pub async fn discipline_deposer_observations(
        &self,
        id: Uuid,
        b: &ObservationsBody,
    ) -> Result<DefenseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{id}/observations"),
            corps(b)?,
        )
        .await
    }
}
