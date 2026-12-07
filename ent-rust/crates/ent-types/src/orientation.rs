//! Types JSON du socle 23, lot B8a « orientation : destinations et campagnes ».
//!
//! Aucune règle ici : le serveur décide (droits, machine d'états, cohérence des étapes). Aucune donnée d'élève.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationSaisieDto {
    pub code: String,
    pub libelle: String,
    /// `niveau`, `voie`, `serie`, `formation`, `maintien` ou `autre`.
    pub nature: String,
    #[serde(default = "vrai")]
    pub interne: bool,
    #[serde(default)]
    pub niveau_cible_id: Option<Uuid>,
    #[serde(default)]
    pub ordre: i16,
}

fn vrai() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationMajDto {
    pub libelle: String,
    /// Absent : l'ordre ne change pas.
    #[serde(default)]
    pub ordre: Option<i16>,
    /// Absent : l'archivage ne change pas ; `true` archive, `false` rétablit.
    #[serde(default)]
    pub archivee: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DestinationDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub interne: bool,
    pub niveau_cible_id: Option<Uuid>,
    pub ordre: i16,
    pub archivee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneDestinationDto {
    pub destination_id: Uuid,
    #[serde(default)]
    pub par_defaut: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtapeSaisieDto {
    /// `demande_provisoire`, `avis_provisoire`, `demande_definitive`, `proposition`, `decision`, `acceptation`, `appel`.
    pub nature: String,
    pub ouvre_le: DateTime<Utc>,
    pub ferme_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub id: Uuid,
    pub nature: String,
    pub ordre: i16,
    pub ouvre_le: DateTime<Utc>,
    pub ferme_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneSaisieDto {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub libelle: String,
    pub gabarit_code: String,
    /// `famille_dabord` ou `conseil_dabord`.
    pub mode: String,
    pub destinations: Vec<CampagneDestinationDto>,
    pub etapes: Vec<EtapeSaisieDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub libelle: String,
    pub gabarit_code: String,
    pub mode: String,
    pub etat: String,
    pub version: i32,
    pub destinations: Vec<CampagneDestinationDto>,
    pub etapes: Vec<EtapeDto>,
}

/// Copie d'une campagne d'une année à l'autre : les dates se décalent de l'écart entre les deux années.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneCopieDto {
    pub annee_cible_id: Uuid,
    #[serde(default)]
    pub libelle: Option<String>,
}
