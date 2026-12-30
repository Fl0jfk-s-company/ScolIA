//! Dossier de justification d'une décision (INS-67) : rassemblé et journalisé par le serveur,
//! mis en page et imprimé par le navigateur.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionJustification {
    pub titre: String,
    pub lignes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JustificationDto {
    pub titre: String,
    /// Filigrane : qui a produit le document, et quand.
    pub filigrane: String,
    pub sections: Vec<SectionJustification>,
}
