//! Masques nominatifs des boîtes à téléphones : aperçu avant impression.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasqueClasseDto {
    pub classe: String,
    pub effectif: u32,
    /// Encoches libres sur un seul bac.
    pub vides: u32,
    /// Élèves sans encoche sur un seul bac (un second bac les reprend).
    #[serde(default)]
    pub sans_encoche: Vec<String>,
    /// Noms écrits sur deux lignes, coupés ou avec un caractère remplacé : à vérifier.
    #[serde(default)]
    pub retouches: Vec<String>,
    /// Élèves dont le nom n'est pas écrit (« Réservé ») ; seul leur nombre est donné.
    #[serde(default)]
    pub non_nommes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasqueApercuDto {
    pub capacite: u32,
    pub classes: Vec<MasqueClasseDto>,
}
