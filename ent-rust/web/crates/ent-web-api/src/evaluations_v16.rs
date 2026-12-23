//! Évaluations, lot V16 « enseignements externes et contrôle du baccalauréat » (socle 21, EVA-242, EVA-280).
//! Routes `/eva/v16/*` d'`ent-api/src/evaluations_v16.rs` ; types d'`ent-types::evaluations_v16`. Les droits
//! (direction, secrétariat, professeur principal), la classe, la période et les traces sont décidés par le serveur.

use ent_types::evaluations_v16::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /eva/v16/externes-attendus` (EVA-242) : moyennes externes attendues d'une classe pour une période.
    pub async fn eva16_attendues(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<MoyennesAttenduesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v16/externes-attendus?classe_id={classe_id}&periode_id={periode_id}"),
            None,
        )
        .await
    }

    /// `GET /eva/v16/enseignements-externes/{id}/relance-preparee` : message à relire, rien n'est envoyé.
    pub async fn eva16_relance_preparee(
        &self,
        enseignement: Uuid,
        periode_id: Uuid,
    ) -> Result<RelancePrepareeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/eva/v16/enseignements-externes/{enseignement}/relance-preparee?periode_id={periode_id}"
            ),
            None,
        )
        .await
    }

    /// `GET /eva/v16/enseignements-externes/{id}/relances`.
    pub async fn eva16_relances(
        &self,
        enseignement: Uuid,
    ) -> Result<Vec<RelanceExterneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v16/enseignements-externes/{enseignement}/relances"),
            None,
        )
        .await
    }

    /// `POST /eva/v16/enseignements-externes/{id}/relances` : trace une relance faite par la personne.
    pub async fn eva16_tracer_relance(
        &self,
        enseignement: Uuid,
        b: &TracerRelanceBody,
    ) -> Result<RelanceExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v16/enseignements-externes/{enseignement}/relances"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v16/enseignements-externes/{id}/modifier` (direction, motif obligatoire) : renvoie le journal.
    pub async fn eva16_modifier(
        &self,
        enseignement: Uuid,
        b: &ModifierEnseignementExterneBody,
    ) -> Result<Vec<JournalEnseignementExterneDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v16/enseignements-externes/{enseignement}/modifier"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v16/enseignements-externes/{id}/journal`.
    pub async fn eva16_journal(
        &self,
        enseignement: Uuid,
    ) -> Result<Vec<JournalEnseignementExterneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v16/enseignements-externes/{enseignement}/journal"),
            None,
        )
        .await
    }

    /// `GET /eva/v16/controle-bac` (EVA-280) : une lecture, rien n'est bloqué.
    pub async fn eva16_controle_bac(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<ControleBacDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v16/controle-bac?classe_id={classe_id}&periode_id={periode_id}"),
            None,
        )
        .await
    }
}
