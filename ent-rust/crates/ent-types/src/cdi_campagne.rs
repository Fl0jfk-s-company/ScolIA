//! Socle 45 (CDI) : planches à imprimer (étiquettes, cartes), campagne de retour de fin d'année, reprise des prêts en cours.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un PDF à enregistrer, avec le nombre de cases imprimées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlancheCdiDto {
    pub nom: String,
    pub pdf_base64: String,
    pub nombre: i64,
}

/// Les exemplaires à étiqueter : ceux d'une notice, ou ceux entrés depuis une date (l'un des deux).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtiquettesCdiDto {
    pub notice_id: Option<Uuid>,
    pub depuis: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CartesClasseDto {
    pub classe_id: Uuid,
    pub categorie: String,
    /// Refaire aussi les cartes existantes (les anciennes sont alors révoquées).
    #[serde(default)]
    pub remplacer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneRetourDto {
    pub date_butoir: NaiveDate,
    /// Compter sans rien envoyer.
    pub apercu: bool,
}

/// Des nombres seulement, jamais de titre ni de nom (R-CDI4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseRetourDto {
    pub classe: String,
    pub emprunteurs: i64,
    pub documents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanCampagneDto {
    pub emprunteurs: i64,
    pub documents: i64,
    pub envoyes: i64,
    pub sans_compte: i64,
    pub classes: Vec<ClasseRetourDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPretsDto {
    pub csv: String,
    /// Catégorie appliquée à un emprunteur sans carte.
    pub categorie: String,
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatImportPretsDto {
    pub prets: i64,
    pub erreurs: Vec<String>,
}

/// CDI-117, CDI-263 : la fiche (notice ou auteur) en double, absorbée par celle désignée dans l'adresse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusionCdiDto {
    pub absorbee_id: Uuid,
}

/// CDI-279 : la carte du professeur qui reprend la série.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransfertSerieDto {
    pub jeton: String,
}

/// CDI-130 : le catalogue au format d'échange des logiciels de CDI (UNIMARC ISO 2709).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportUnimarcDto {
    pub fichier_base64: String,
}
