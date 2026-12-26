//! Mentions légales et confidentialité : `GET /public/mentions` (sans session) et réglage
//! `GET/PUT /etablissement/mentions` (direction).

use ent_types::mentions::{MentionsPubliquesDto, MentionsReglageDto, MentionsSaisieDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Chemin public ; l'établissement n'est précisé que si l'adresse ne suffit pas à le désigner.
pub fn chemin_publiques(etablissement: Option<Uuid>) -> String {
    match etablissement {
        Some(e) => format!("/public/mentions?etablissement_id={e}"),
        None => "/public/mentions".to_string(),
    }
}

impl ApiClient {
    pub async fn mentions_publiques(
        &self,
        etablissement: Option<Uuid>,
    ) -> Result<MentionsPubliquesDto, ApiError> {
        self.appel(Methode::Get, &chemin_publiques(etablissement), None)
            .await
    }

    pub async fn mentions_reglage(&self) -> Result<MentionsReglageDto, ApiError> {
        self.appel(Methode::Get, "/etablissement/mentions", None)
            .await
    }

    pub async fn mentions_definir(
        &self,
        saisie: &MentionsSaisieDto,
    ) -> Result<MentionsReglageDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/etablissement/mentions", Some(corps))
            .await
    }
}
