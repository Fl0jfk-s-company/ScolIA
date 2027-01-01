//! Construction des versions d'emploi du temps (socle 10, lot T1) : brouillons, placements,
//! conflits et reprise de l'emploi du temps importé. Mêmes noms de champs que `ent-db::edt_versions`.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionEdtDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    /// `base` | `temporaire`.
    pub nature: String,
    #[serde(default)]
    pub base_version_id: Option<Uuid>,
    #[serde(default)]
    pub periode_libelle: Option<String>,
    /// `brouillon` | `publiee` | `abandonnee`…
    pub etat: String,
    #[serde(default)]
    pub valable_du: Option<NaiveDate>,
    #[serde(default)]
    pub valable_au: Option<NaiveDate>,
    pub provisoire: bool,
    pub origine: String,
    #[serde(default)]
    pub publiee_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementEdtDto {
    pub id: Uuid,
    pub version_id: Uuid,
    pub piece_id: Uuid,
    pub cours_id: Uuid,
    pub jour_semaine: i16,
    #[serde(default)]
    pub creneau_debut_code: Option<String>,
    #[serde(default)]
    pub duree_creneaux: Option<i16>,
    #[serde(default)]
    pub heure_debut_libre: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin_libre: Option<NaiveTime>,
    pub semaine_type: String,
    pub verrouille: bool,
    pub origine: String,
    #[serde(default)]
    pub creneau_id: Option<Uuid>,
    pub lieux: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleVersionBody {
    pub libelle: String,
    #[serde(default)]
    pub base_version_id: Option<Uuid>,
    #[serde(default)]
    pub periode_libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionPlacementDto {
    pub jour_semaine: i16,
    pub creneau_debut_code: String,
    pub duree_creneaux: i16,
    /// `toutes` ou étiquette de semaine (`A`, `B`…).
    pub semaine_type: String,
    #[serde(default)]
    pub lieux: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauPlacementBody {
    pub cours_id: Uuid,
    pub position: PositionPlacementDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflitPlanDto {
    /// `cours` | `intervenant` | `lieu`.
    pub nature: String,
    pub placement_a: Uuid,
    pub placement_b: Uuid,
    pub jour_semaine: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreneauSansCoursDto {
    pub creneau_id: Uuid,
    pub classe: String,
    pub matiere_libelle: String,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportRepriseDto {
    pub version_id: Uuid,
    pub placements_crees: i64,
    pub placements_mis_a_jour: i64,
    pub placements_inchanges: i64,
    pub placements_retires: i64,
    pub hors_grille: i64,
    pub sans_lieu: i64,
    pub sans_cours: Vec<CreneauSansCoursDto>,
}

/// Verrouiller ou déverrouiller des placements d'un brouillon (`POST /edt/versions/{id}/verrous`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerrousBody {
    pub placement_ids: Vec<Uuid>,
    pub verrouiller: bool,
}

/// Échanger la place de deux cours (`POST /edt/placements/{id}/echanger`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchangePlacementBody {
    pub avec: Uuid,
}

/// Une séance du découpage d'un cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceBesoinDto {
    pub duree_creneaux: i16,
    /// `toutes` ou étiquette de semaine (`A`, `B`…).
    pub semaine_type: String,
    #[serde(default)]
    pub placee: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BesoinEdtDto {
    pub cours_id: Uuid,
    pub heures_hebdo: f64,
    /// Découpage fixé à la main.
    pub ajuste: bool,
    pub pieces: Vec<PieceBesoinDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglerBesoinBody {
    /// Vide : revenir au volume du cours.
    pub pieces: Vec<PieceBesoinDto>,
}
