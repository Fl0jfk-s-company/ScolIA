//! Traduction des messages aux familles (I-015) et langue de la personne.

use ent_types::dossier::PreferencesDto;
use ent_types::traduction::{
    AttestationAipdBody, ReglageTraductionBody, ReglageTraductionDto, TraductionDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST …/traduction` : traduit ou rend l'existante.
    pub async fn traduire_message(
        &self,
        fil: Uuid,
        message: Uuid,
    ) -> Result<TraductionDto, ApiError> {
        let chemin = format!("/messages/fils/{fil}/messages/{message}/traduction");
        self.appel(Methode::Post, &chemin, None).await
    }

    /// `POST …/traduction/signaler` : masque la traduction pour tous.
    pub async fn signaler_traduction(&self, fil: Uuid, message: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/messages/fils/{fil}/messages/{message}/traduction/signaler");
        self.appel(Methode::Post, &chemin, None).await
    }

    /// `GET /messagerie/traduction/reglage`.
    pub async fn reglage_traduction(&self) -> Result<ReglageTraductionDto, ApiError> {
        self.appel(Methode::Get, "/messagerie/traduction/reglage", None)
            .await
    }

    /// `PUT /messagerie/traduction/reglage`.
    pub async fn regler_traduction(
        &self,
        b: &ReglageTraductionBody,
    ) -> Result<ReglageTraductionDto, ApiError> {
        self.appel(
            Methode::Put,
            "/messagerie/traduction/reglage",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /ia/attestation-aipd`.
    pub async fn attester_aipd(&self, attester: bool) -> Result<(), ApiError> {
        let b = AttestationAipdBody { attester };
        self.appel(Methode::Post, "/ia/attestation-aipd", Some(corps(&b)?))
            .await
    }

    /// `GET /dossier/moi/preferences` : langue et préférences de contact de la personne connectée.
    pub async fn mes_preferences_contact(&self) -> Result<PreferencesDto, ApiError> {
        self.appel(Methode::Get, "/dossier/moi/preferences", None)
            .await
    }

    /// `PUT /dossier/moi/preferences` (remplace l'ensemble).
    pub async fn definir_mes_preferences_contact(
        &self,
        p: &PreferencesDto,
    ) -> Result<PreferencesDto, ApiError> {
        self.appel(Methode::Put, "/dossier/moi/preferences", Some(corps(p)?))
            .await
    }
}
