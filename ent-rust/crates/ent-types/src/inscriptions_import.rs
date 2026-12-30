//! I11 : import par tableur des élèves affectés (dossiers « affectes » à compléter, jamais d'élève créé).

use serde::{Deserialize, Serialize};

/// Colonnes reconnues, séparées par des points-virgules ; les trois premières sont obligatoires.
pub const COLONNES_AFFECTES: &str =
    "nom;prenom;date_naissance;sexe;ine;niveau;resp1_nom;resp1_prenom;resp1_email;resp1_telephone";

/// `POST /inscriptions/campagnes/{id}/affectes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAffectesBody {
    /// Contenu du fichier CSV (UTF-8, séparateur `;`), ligne d'en-tête comprise.
    pub contenu: String,
    /// `false` : on lit et on dit ce qui sera créé, sans rien enregistrer.
    #[serde(default)]
    pub appliquer: bool,
    /// Avec `appliquer` : écrire aux familles dont le fichier donne l'adresse pour qu'elles complètent le dossier.
    #[serde(default)]
    pub prevenir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImportAffectesDto {
    /// Numéro de la ligne dans le fichier (l'en-tête est la ligne 1).
    pub ligne: u32,
    pub nom: String,
    pub prenom: String,
    /// `a_creer`, `cree`, `deja_present` ou `rejet`.
    pub sort: String,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAffectesDto {
    pub lignes: Vec<LigneImportAffectesDto>,
    pub crees: u32,
    /// Familles à qui un message a été préparé.
    #[serde(default)]
    pub prevenus: u32,
}
