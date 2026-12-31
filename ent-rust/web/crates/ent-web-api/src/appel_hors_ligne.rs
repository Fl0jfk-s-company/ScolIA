//! Appel hors ligne (socle 12, lot AS10) : conflits d'opérations reçues après coup, à trancher par la vie scolaire. Routes
//! `/assiduite/conflits-hors-ligne*` d'`ent-api` ; le serveur décide des droits (`appel.corriger`). L'envoi des lots se fait
//! depuis les applications mobiles.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConflitHorsLigne {
    pub operation_id: Uuid,
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub jour: Option<NaiveDate>,
    pub etat_propose: String,
    pub minutes: Option<i32>,
    pub lieu_code: Option<String>,
    pub raison_code: String,
    pub raison_libelle: String,
    pub saisie_appareil_le: DateTime<Utc>,
    pub recue_le: DateTime<Utc>,
}

#[derive(Serialize)]
struct DecisionCorps<'a> {
    decision: &'a str,
    motif: Option<&'a str>,
}

/// Refus d'accès répétés à des appels (AS0).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct RefusRepetes {
    pub jour: chrono::NaiveDate,
    pub personne: String,
    pub refus: i64,
    pub appels: i64,
}

/// Geste d'appel envoyé par un téléphone révoqué depuis.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct OperationRevoquee {
    pub eleve_nom: String,
    pub personne: String,
    pub appareil: String,
    pub motif: String,
    pub etat: String,
    pub resultat: String,
    pub recue_le: chrono::DateTime<chrono::Utc>,
}

impl ApiClient {
    pub async fn appels_operations_revoquees(&self) -> Result<Vec<OperationRevoquee>, ApiError> {
        self.appel(
            Methode::Get,
            "/assiduite/appareils-revoques/operations",
            None,
        )
        .await
    }

    pub async fn refus_acces_appels(&self) -> Result<Vec<RefusRepetes>, ApiError> {
        self.appel(Methode::Get, "/assiduite/refus-acces", None)
            .await
    }

    /// `GET /assiduite/conflits-hors-ligne` : conflits non tranchés.
    pub async fn conflits_hors_ligne(&self) -> Result<Vec<ConflitHorsLigne>, ApiError> {
        self.appel(Methode::Get, "/assiduite/conflits-hors-ligne", None)
            .await
    }

    /// `POST /assiduite/conflits-hors-ligne/{id}/decision` : `appliquer` (motif obligatoire) ou `ecarter`.
    pub async fn conflit_hors_ligne_trancher(
        &self,
        operation: Uuid,
        decision: &str,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let c = serde_json::to_value(DecisionCorps { decision, motif })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/assiduite/conflits-hors-ligne/{operation}/decision"),
                Some(c),
            )
            .await?;
        Ok(())
    }
}
