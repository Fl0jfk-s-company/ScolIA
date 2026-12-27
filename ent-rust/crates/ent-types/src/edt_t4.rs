//! Tableau « demain » de la vie scolaire (socle 10, lot T4) : ce que l'écran lit de
//! `GET /edt/demain`.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanenceDemainDto {
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub effectif: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangementsDemainDto {
    pub annulees: i64,
    pub deplacees: i64,
    pub neutralisees: i64,
    pub modifiees: i64,
    pub ajoutees: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauDemainDto {
    pub jour: NaiveDate,
    /// Seul le nombre est affiché ici.
    pub intervenants_absents: Vec<serde_json::Value>,
    pub seances_non_assurees: Vec<serde_json::Value>,
    pub remplacements_faits: i64,
    pub remplacements_a_faire: i64,
    pub salles_fermees: Vec<serde_json::Value>,
    pub changements: ChangementsDemainDto,
    pub permanences: Vec<PermanenceDemainDto>,
}
