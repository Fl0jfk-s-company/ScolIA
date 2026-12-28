//! Socle 36, lot SO12 : routes `/reprise/suivi-social/…`. Aucun contenu d'ancien signalement ne part d'ici.

use ent_types::reprise_suivi::*;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn reprise_suivi_ouvrir(
        &self,
        origines: Vec<String>,
    ) -> Result<Vec<DecisionLue>, ApiError> {
        self.appel(
            Methode::Post,
            "/reprise/suivi-social/ouverture",
            corps(&OuvertureBody { origines })?,
        )
        .await
    }

    pub async fn reprise_suivi_decider(
        &self,
        b: &DecisionBody,
    ) -> Result<DecisionRendue, ApiError> {
        self.appel(Methode::Post, "/reprise/suivi-social/decisions", corps(b)?)
            .await
    }

    pub async fn reprise_suivi_bilan(&self) -> Result<BilanReprise, ApiError> {
        self.appel(Methode::Get, "/reprise/suivi-social/bilan", None)
            .await
    }

    pub async fn reprise_suivi_destruction(&self, b: &DestructionBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/reprise/suivi-social/destructions",
            corps(b)?,
        )
        .await
    }
}
