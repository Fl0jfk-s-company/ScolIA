//! Identité des documents (socle 7) : le style, la couleur, le logo et les mentions de l'établissement.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentiteDocumentsDto {
    /// `classique`, `contemporaine` ou `epuree`.
    pub style_code: String,
    /// `#RRGGBB` ; absente = couleur de départ.
    pub couleur: Option<String>,
    pub mentions_pied: Option<String>,
    /// `gauche` ou `droite`.
    pub fenetre_enveloppe: String,
    pub logo_depose: bool,
    /// En-tête tel qu'il sera imprimé (profil de l'établissement).
    pub etablissement: String,
    pub coordonnees: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentiteDocumentsBody {
    pub style_code: String,
    pub couleur: Option<String>,
    pub mentions_pied: Option<String>,
    pub fenetre_enveloppe: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogoBody {
    pub contenu_base64: String,
}
