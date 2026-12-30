//! Structure de l'établissement (socle 5, lot S2) : sites, bâtiments et salles. Types JSON des routes
//! `ent-api/src/structure.rs`, identiques à ceux d'`ent-db::structure_lieux`. Aucune logique métier : les
//! rattachements, la fermeture et les droits (`referentiel.lire`, `referentiel.gerer`) sont décidés par le serveur.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Types de salle reconnus par le serveur (liste fermée).
pub const TYPES_SALLE: [&str; 11] = [
    "banalisee",
    "laboratoire",
    "informatique",
    "gymnase",
    "atelier",
    "cdi",
    "musique",
    "arts",
    "amphitheatre",
    "exterieur",
    "autre",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteDetailDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub uai: Option<String>,
    #[serde(default)]
    pub degres: Vec<String>,
    #[serde(default)]
    pub couleur: Option<String>,
    #[serde(default)]
    pub fuseau_horaire: Option<String>,
    #[serde(default)]
    pub actif: bool,
    #[serde(default)]
    pub ferme_le: Option<NaiveDate>,
    #[serde(default)]
    pub nb_salles_ouvertes: i64,
}

/// Modification d'un site : un champ absent est conservé, une chaîne vide efface (sauf le libellé).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteModifDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adresse: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uai: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatimentDto {
    pub id: Uuid,
    pub site_id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub ferme_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalleDetailDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub site_code: Option<String>,
    #[serde(default)]
    pub batiment_id: Option<Uuid>,
    #[serde(default)]
    pub batiment_code: Option<String>,
    #[serde(default)]
    pub lieu_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_code: Option<String>,
    #[serde(default)]
    pub etage: Option<String>,
    pub type_salle: String,
    #[serde(default)]
    pub capacite: Option<i32>,
    #[serde(default)]
    pub equipements: Vec<String>,
    #[serde(default)]
    pub accessible_pmr: Option<bool>,
    #[serde(default)]
    pub reservable: bool,
    #[serde(default)]
    pub actif: bool,
    #[serde(default)]
    pub ferme_le: Option<NaiveDate>,
    /// Salle historique jamais rattachée à un site : à corriger par la gestion.
    #[serde(default)]
    pub sans_site: bool,
}

/// Création ou remplacement complet d'une salle (`POST /structure/salles`, `PUT /structure/salles/{id}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalleSaisieDto {
    pub code: String,
    pub libelle: String,
    pub site_id: Uuid,
    pub batiment_id: Option<Uuid>,
    pub lieu_id: Option<Uuid>,
    pub etage: Option<String>,
    pub type_salle: String,
    pub capacite: Option<i32>,
    pub equipements: Vec<String>,
    pub accessible_pmr: Option<bool>,
    /// Absent : valeur du paramètre de l'établissement.
    pub reservable: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejetImportDto {
    /// Numéro de ligne dans le fichier (l'en-tête est la ligne 1).
    pub ligne: usize,
    #[serde(default)]
    pub code: Option<String>,
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportImportSallesDto {
    /// `true` : rien n'a été écrit, c'est ce qui se passerait.
    pub apercu: bool,
    pub lignes: usize,
    pub creees: usize,
    pub modifiees: usize,
    pub inchangees: usize,
    #[serde(default)]
    pub rejets: Vec<RejetImportDto>,
}

/// STR-109 — un lieu extérieur (gymnase, piscine, salle prêtée) : `GET /structure/lieux`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LieuDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub proprietaire: Option<String>,
    #[serde(default)]
    pub convention_document_id: Option<Uuid>,
    #[serde(default)]
    pub trajet_minutes: Option<i16>,
    #[serde(default)]
    pub mode_trajet: Option<String>,
    #[serde(default)]
    pub ferme_le: Option<chrono::NaiveDate>,
}

/// `POST /structure/lieux`, `PUT /structure/lieux/{id}` : la saisie complète.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LieuSaisieDto {
    pub code: String,
    pub libelle: String,
    pub adresse: Option<String>,
    pub proprietaire: Option<String>,
    pub convention_document_id: Option<Uuid>,
    pub trajet_minutes: Option<i16>,
    pub mode_trajet: Option<String>,
}
