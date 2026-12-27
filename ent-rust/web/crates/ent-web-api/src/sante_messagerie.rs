//! Messagerie de l'infirmerie (socle 34, lot S10) : routes `/sante/messagerie/*` d'`ent-api/src/sante_s10.rs`.
//! La boîte elle-même est celle de la messagerie ; rien de médical ne passe ici.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AvertissementInfirmerie {
    pub avertissement: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VerificationTexte {
    pub avertissement: String,
    /// Rappel doux : n'empêche jamais l'envoi.
    pub rappel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PersonneBoiteInfirmerie {
    pub personne_id: Uuid,
    pub nom_affiche: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EtatBoiteInfirmerie {
    pub boite_id: Option<Uuid>,
    pub boite_active: bool,
    pub cercle: Vec<PersonneBoiteInfirmerie>,
    pub manquants: Vec<PersonneBoiteInfirmerie>,
    pub hors_cercle: Vec<PersonneBoiteInfirmerie>,
}

impl ApiClient {
    pub async fn sante_messagerie_avertissement(
        &self,
    ) -> Result<AvertissementInfirmerie, ApiError> {
        self.appel(Methode::Get, "/sante/messagerie/avertissement", None)
            .await
    }

    /// Le texte n'est ni conservé ni tracé par le serveur.
    pub async fn sante_messagerie_verifier(
        &self,
        texte: &str,
    ) -> Result<VerificationTexte, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/messagerie/verifier",
            Some(json!({ "texte": texte })),
        )
        .await
    }

    pub async fn sante_messagerie_etat(&self) -> Result<EtatBoiteInfirmerie, ApiError> {
        self.appel(Methode::Get, "/sante/messagerie/etat", None)
            .await
    }

    pub async fn sante_messagerie_aligner(&self) -> Result<EtatBoiteInfirmerie, ApiError> {
        self.appel(Methode::Post, "/sante/messagerie/aligner", Some(json!({})))
            .await
    }
}
