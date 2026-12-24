//! R-transactions SEPA (socle 25, lot P4) : routes `/paiements/rtransactions`, `/paiements/referentiel-motifs` et
//! `/paiements/mes-incidents` d'`ent-api`. Le serveur décide (droits, délais, fenêtres, contre-passation) ; ce client transporte.
//! Aucun IBAN ne revient jamais.

use ent_types::paiements_rtransactions::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/rtransactions` : les R-transactions de l'établissement (comptabilité).
    pub async fn rtransactions(&self) -> Result<Vec<RtransactionDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/rtransactions", None)
            .await
    }

    /// `GET /paiements/referentiel-motifs` : motifs ISO du référentiel versionné.
    pub async fn referentiel_motifs(&self) -> Result<ReferentielMotifsDto, ApiError> {
        self.appel(Methode::Get, "/paiements/referentiel-motifs", None)
            .await
    }

    /// `POST /paiements/rtransactions` : enregistre l'avis de la banque ou le geste de l'établissement.
    pub async fn rtransaction_enregistrer(
        &self,
        nature: &str,
        prelevement: Uuid,
        code: &str,
        recue_le: Option<&str>,
        motif: Option<&str>,
    ) -> Result<RtransactionDto, ApiError> {
        let c = serde_json::json!({
            "type_rtransaction": nature, "prelevement_id": prelevement, "code": code, "recue_le": recue_le, "motif": motif,
        });
        self.appel(Methode::Post, "/paiements/rtransactions", Some(c))
            .await
    }

    /// `POST /paiements/rtransactions/revocation-lot` : révoque avant règlement les lignes en cours d'un lot remis.
    pub async fn rtransaction_revoquer_lot(
        &self,
        lot: Uuid,
        motif: &str,
    ) -> Result<RapportRevocationLotDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/rtransactions/revocation-lot",
            Some(serde_json::json!({ "lot_id": lot, "motif": motif })),
        )
        .await
    }

    /// `POST /paiements/rtransactions/{id}/representation` : annonce de nouveau l'échéance (pré-notification spécifique).
    pub async fn rtransaction_representer(
        &self,
        id: Uuid,
        date: &str,
    ) -> Result<RtransactionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/rtransactions/{id}/representation"),
            Some(serde_json::json!({ "date": date })),
        )
        .await
    }

    /// `POST /paiements/rtransactions/{id}/enquete/preuve` : joint la preuve de signature du mandat.
    pub async fn rtransaction_preuve(&self, id: Uuid) -> Result<RtransactionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/rtransactions/{id}/enquete/preuve"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /paiements/rtransactions/{id}/enquete/conclusion` : conclut l'enquête (N3).
    pub async fn rtransaction_conclure(
        &self,
        id: Uuid,
        fondee: bool,
        conclusion: &str,
    ) -> Result<RtransactionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/rtransactions/{id}/enquete/conclusion"),
            Some(serde_json::json!({ "fondee": fondee, "conclusion": conclusion })),
        )
        .await
    }

    /// `GET /paiements/mes-incidents` : les incidents de prélèvement de mes foyers (payeur), expliqués.
    pub async fn mes_incidents(&self) -> Result<Vec<IncidentFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-incidents", None)
            .await
    }
}
