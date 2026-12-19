//! Orientation (socle 37, OR9) : devenir des anciens élèves, consentements, indicateurs agrégés.
//! Le serveur masque les effectifs inférieurs à 5 et décide des droits ; ce client ne fait qu'appeler.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DevenirOri {
    pub situation: String,
    pub formation: Option<String>,
    pub uai: Option<String>,
    /// `declaration`, `secretariat`, `affectation` ou `admission`.
    pub source: String,
    pub le: NaiveDate,
    pub efface: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IndicateurDevenirOri {
    pub situation: String,
    /// Absent quand l'effectif est inférieur à 5 (masqué).
    pub effectif: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeductionDevenirOri {
    pub depuis_affectation: i64,
    pub depuis_admission: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AncienConsentantOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

impl ApiClient {
    /// `GET /orientation/devenir?eleve_id=`.
    pub async fn ori_devenir(&self, eleve: Uuid) -> Result<Option<DevenirOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/devenir?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `PUT /orientation/devenir` : déclaration par le secrétariat pour un ancien élève.
    pub async fn ori_devenir_declarer(
        &self,
        eleve: Uuid,
        situation: &str,
        formation: Option<&str>,
        uai: Option<&str>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                "/orientation/devenir",
                Some(serde_json::json!({
                    "eleve_id": eleve, "situation": situation, "formation": formation, "uai": uai,
                })),
            )
            .await?;
        Ok(())
    }

    /// `POST /orientation/devenir/deduction` : déduit le devenir des affectations et admissions.
    pub async fn ori_devenir_deduire(&self) -> Result<DeductionDevenirOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/devenir/deduction",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /orientation/devenir/indicateurs`.
    pub async fn ori_devenir_indicateurs(&self) -> Result<Vec<IndicateurDevenirOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/devenir/indicateurs", None)
            .await
    }

    /// `GET /orientation/anciens/consentants?nature=`.
    pub async fn ori_anciens_consentants(
        &self,
        nature: &str,
    ) -> Result<Vec<AncienConsentantOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/anciens/consentants?nature={nature}"),
            None,
        )
        .await
    }
}
