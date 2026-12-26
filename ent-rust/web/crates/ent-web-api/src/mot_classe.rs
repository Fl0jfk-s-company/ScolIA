//! EQ097 : le même mot au carnet pour une classe (`POST /messages/mots/classe`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Serialize)]
pub struct MotDeClasseBody {
    pub eleve_ids: Vec<Uuid>,
    #[serde(rename = "type")]
    pub type_mot: String,
    pub categorie: Option<String>,
    pub corps: String,
    pub signature_requise: bool,
    pub responsables_seulement: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BilanMotDeClasse {
    #[serde(default)]
    pub ecrits: Vec<Uuid>,
    #[serde(default)]
    pub non_ecrits: Vec<Uuid>,
}

impl ApiClient {
    pub async fn ecrire_mot_classe(
        &self,
        corps: &MotDeClasseBody,
    ) -> Result<BilanMotDeClasse, ApiError> {
        let json = serde_json::to_value(corps).unwrap_or_default();
        self.appel(Methode::Post, "/messages/mots/classe", Some(json))
            .await
    }
}
