//! Génération et réparation de l'emploi du temps (socle 10, lots T8b et T16). Mêmes noms de champs que `ent-db`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManqueGenerationDto {
    pub cours_libelle: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub duree: i16,
    pub cases: i32,
    pub trop_long: bool,
    pub plage_fermee: i32,
    pub intervenant_indisponible: i32,
    pub intervenant_pris: i32,
    pub classe_prise: i32,
    pub salle_prise: i32,
    pub aucune_salle_du_type: bool,
    #[serde(default)]
    pub journee_hors_limite: i32,
}

/// Pause de midi et amplitude des journées, en minutes (0 : pas de limite).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageCalculDto {
    pub pause_eleves: i16,
    pub pause_profs: i16,
    pub amplitude_eleves: i16,
    pub amplitude_profs: i16,
    pub obligatoire: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationEdtDto {
    pub id: Uuid,
    pub version_source_id: Uuid,
    #[serde(default)]
    pub version_id: Option<Uuid>,
    /// `completer`, `recalculer` ou `reparer`.
    pub mode: String,
    /// `en_calcul`, `terminee` ou `echec`.
    pub etat: String,
    #[serde(default)]
    pub motif_echec: Option<String>,
    pub placees: i32,
    pub non_placees: i32,
    pub deplacees: i32,
    pub cours_sans_heures: i32,
    pub trous_classes: i32,
    pub trous_professeurs: i32,
    pub repetitions: i32,
    pub voeux_non_suivis: i32,
    pub budget_epuise: bool,
    #[serde(default)]
    pub pauses_courtes: i32,
    #[serde(default)]
    pub journees_longues: i32,
    pub cree_le: DateTime<Utc>,
    #[serde(default)]
    pub manques: Vec<ManqueGenerationDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenererEdtBody {
    pub mode: String,
    #[serde(default)]
    pub graine: Option<i64>,
}
