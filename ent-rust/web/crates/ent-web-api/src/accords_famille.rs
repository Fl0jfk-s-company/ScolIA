//! Autorisations et consentements de la famille (socle 18) : `GET /accords/mes`, `POST /accords/decider`,
//! `POST /accords/retirer`. Le décideur ne voit que sa propre décision ; le serveur juge sa qualité.

use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonUsageAccord {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub ma_decision: Option<bool>,
    #[serde(default)]
    pub a_renouveler: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonAccordFamille {
    pub objet_code: String,
    pub libelle: String,
    #[serde(default)]
    pub texte: String,
    #[serde(default)]
    pub usages: Vec<MonUsageAccord>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccordsDuSujet {
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub accords: Vec<MonAccordFamille>,
}

impl ApiClient {
    pub async fn mes_accords(&self) -> Result<Vec<AccordsDuSujet>, ApiError> {
        self.appel(Methode::Get, "/accords/mes", None).await
    }

    pub async fn decider_accord(
        &self,
        objet_code: &str,
        eleve_id: Option<Uuid>,
        usages: &[(String, bool)],
    ) -> Result<(), ApiError> {
        let usages: Vec<_> = usages
            .iter()
            .map(|(code, accorde)| serde_json::json!({ "code": code, "accorde": accorde }))
            .collect();
        let corps =
            serde_json::json!({ "objet_code": objet_code, "eleve_id": eleve_id, "usages": usages });
        self.appel::<serde_json::Value>(Methode::Post, "/accords/decider", Some(corps))
            .await
            .map(|_| ())
    }
}
