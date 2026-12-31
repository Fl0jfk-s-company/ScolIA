//! Élèves à affecter et affectation en lot à une classe (socle 5, STR-65 et STR-68).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse de `GET /structure/a-affecter` (les champs non lus par l'écran sont ignorés).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AAffecterApi {
    #[serde(default)]
    pub noms: Vec<(Uuid, String)>,
    pub sans_classe: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LotAffectationBody {
    pub classe_id: Uuid,
    pub eleves: Vec<Uuid>,
    pub date_effet: Option<chrono::NaiveDate>,
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotAffectationApi {
    pub applique: bool,
    pub affectes: Vec<Uuid>,
    pub deja_dans_la_classe: Vec<Uuid>,
    pub refuses: Vec<serde_json::Value>,
}

impl ApiClient {
    pub async fn eleves_a_affecter(&self) -> Result<AAffecterApi, ApiError> {
        self.appel(Methode::Get, "/structure/a-affecter", None)
            .await
    }

    pub async fn affecter_en_lot(
        &self,
        b: &LotAffectationBody,
    ) -> Result<LotAffectationApi, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/structure/affectations/lot", Some(corps))
            .await
    }
}
