//! Renouvellement de rentrée des accords (socle 18, lot FO8) : routes `/accords/renouvellement`, `/accords/campagne` et
//! `/accords/revue` d'`ent-api`. Qualité du décideur, usages repris, version relue et droits sont décidés par le serveur.

use ent_types::accords_renouvellement::*;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /accords/renouvellement` : ce que ma famille peut reprendre de l'an dernier.
    pub async fn accords_renouvellement(&self) -> Result<PlanRenouvellementDto, ApiError> {
        self.appel(Methode::Get, "/accords/renouvellement", None)
            .await
    }

    /// `POST /accords/renouvellement/reprendre`.
    pub async fn accords_reprendre(&self, b: &ReprendreBody) -> Result<DecisionReprise, ApiError> {
        self.appel(
            Methode::Post,
            "/accords/renouvellement/reprendre",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /accords/campagne` : suivi de la campagne la plus récente (`None` : aucune).
    pub async fn accords_campagne(&self) -> Result<Option<SuiviCampagneDto>, ApiError> {
        self.appel(Methode::Get, "/accords/campagne", None).await
    }

    /// `POST /accords/campagne`.
    pub async fn accords_ouvrir_campagne(
        &self,
        message: Option<String>,
    ) -> Result<CampagneRenouvellement, ApiError> {
        self.appel(
            Methode::Post,
            "/accords/campagne",
            Some(corps(&OuvrirCampagneBody { message })?),
        )
        .await
    }

    /// `POST /accords/campagne/cloturer`.
    pub async fn accords_cloturer_campagne(&self) -> Result<CampagneRenouvellement, ApiError> {
        self.appel(
            Methode::Post,
            "/accords/campagne/cloturer",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /accords/campagne/relancer` : nombre de comptes prévenus.
    pub async fn accords_relancer_campagne(&self) -> Result<i64, ApiError> {
        let r: serde_json::Value = self
            .appel(
                Methode::Post,
                "/accords/campagne/relancer",
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.get("destinataires")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0))
    }

    /// `GET /accords/revue`.
    pub async fn accords_revue(&self) -> Result<Vec<RevueObjetDto>, ApiError> {
        self.appel(Methode::Get, "/accords/revue", None).await
    }
}
