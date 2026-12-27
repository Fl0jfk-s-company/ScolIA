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
