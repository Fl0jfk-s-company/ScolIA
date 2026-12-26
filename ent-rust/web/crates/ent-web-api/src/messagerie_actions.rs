//! Messagerie, gestes sur une conversation (socle 16) : signalement, sourdine, correction, retrait, gel, mots à signer,
//! réglage « qui peut écrire à qui ». Les droits sont décidés par le serveur.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalementPose {
    pub fil_gele: bool,
    /// Numéro à rappeler (3018 harcèlement, 119 maltraitance).
    #[serde(default)]
    pub rappel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalementOuvert {
    pub id: Uuid,
    pub fil_id: Uuid,
    pub motif: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MotASigner {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mot: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub signatures_recues: i64,
    pub signatures_attendues: i64,
}

/// Réglage de la matrice « qui peut écrire à qui ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatriceMessagerie {
    pub familles_vers_professeurs: bool,
    pub familles_vers_direction: bool,
    pub eleves_vers_professeurs: bool,
    /// `non`, `delegues` ou `classe`.
    pub eleves_vers_eleves: String,
    /// `non`, `repondre` ou `ouvrir`.
    pub aesh_vers_familles: String,
    pub secretariat_vers_majeurs: bool,
    pub pieces_familles: bool,
}

impl ApiClient {
    pub async fn signaler_conversation(
        &self,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<SignalementPose, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil_id}/signalements"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn signalements_messagerie(&self) -> Result<Vec<SignalementOuvert>, ApiError> {
        self.appel(Methode::Get, "/messagerie/signalements", None)
            .await
    }

    /// `decision` : `classe`, `gel` ou `transmis`.
    pub async fn traiter_signalement(&self, id: Uuid, decision: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/signalements/{id}/traiter"),
            Some(serde_json::json!({ "decision": decision })),
        )
        .await
    }

    pub async fn muet_conversation(&self, fil_id: Uuid, muet: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messages/fils/{fil_id}/muet"),
            Some(serde_json::json!({ "muet": muet })),
        )
        .await
    }

    pub async fn corriger_message(&self, message_id: Uuid, corps: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/corriger"),
            Some(serde_json::json!({ "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn retirer_message(&self, message_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    pub async fn mots_a_signer(&self) -> Result<Vec<MotASigner>, ApiError> {
        self.appel(Methode::Get, "/messages/mots/a-signer", None)
            .await
    }

    pub async fn signer_mot(&self, message_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messages/mots/{message_id}/signer"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn matrice_messagerie(&self) -> Result<MatriceMessagerie, ApiError> {
        self.appel(Methode::Get, "/messagerie/matrice", None).await
    }

    pub async fn definir_matrice_messagerie(
        &self,
        m: &MatriceMessagerie,
    ) -> Result<MatriceMessagerie, ApiError> {
        let corps = serde_json::to_value(m).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/messagerie/matrice", Some(corps))
            .await
    }
}
