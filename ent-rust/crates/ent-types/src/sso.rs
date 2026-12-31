//! Socle 9, lot X8 : connexion avec un compte externe (OpenID Connect).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SsoReglage {
    /// Éteinte tant que l'établissement ne l'a pas ouverte.
    pub actif: bool,
    /// Le personnel doit avoir une passkey pour utiliser un compte externe.
    pub passkey_personnel: bool,
}

/// Retour du fournisseur, à transmettre au serveur.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsoRetour {
    pub code: String,
    pub state: String,
}

/// Compte rattaché à un fournisseur externe, vu par la direction.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SsoLienDto {
    pub id: uuid::Uuid,
    pub user_id: uuid::Uuid,
    pub personne: String,
    pub fournisseur: String,
    pub lie_le: chrono::DateTime<chrono::Utc>,
    pub suspendu_le: Option<chrono::DateTime<chrono::Utc>>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SsoRefusDto {
    pub le: chrono::DateTime<chrono::Utc>,
    pub fournisseur: String,
    /// `inconnu`, `suspendu`, `non_permis` ou `reponse_invalide`.
    pub motif: String,
    pub personne: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SsoMotifBody {
    pub motif: String,
}
