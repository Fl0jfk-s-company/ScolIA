//! Socle 10, EDT-232 et R-E38 : quand les volumes sont dus sur l'année (voie professionnelle et périodes en entreprise),
//! le compte des heures se lit sur l'année entière, et non semaine par semaine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LigneHeuresAnnuellesDto {
    pub cours_id: Uuid,
    pub public: String,
    pub cours: String,
    pub intervenants: Vec<String>,
    pub dues_min: i64,
    /// Séances déjà passées.
    pub faites_min: i64,
    /// Toutes les séances de l'année à l'emploi du temps, passées comprises.
    pub placees_min: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeuresAnnuellesDto {
    pub semaines: u32,
    pub lignes: Vec<LigneHeuresAnnuellesDto>,
}
