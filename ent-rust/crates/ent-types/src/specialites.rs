//! Découverte des spécialités : campagnes, créneaux à places limitées, choix et validation des élèves.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::transversaux::{ClasseTrvDto, PersonneTrvDto};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EleveSpeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub classe: String,
    pub choisis: Vec<Uuid>,
    pub valide: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CreneauSpeDto {
    pub id: Uuid,
    pub specialite: String,
    pub animateur: String,
    pub salle: String,
    pub jour: NaiveDate,
    /// « HH:MM ».
    pub debut: String,
    pub fin: String,
    pub places: i16,
    pub pris: i64,
    /// Noms des inscrits : pour qui gère la campagne, ou anime ce créneau.
    pub inscrits: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CampagneSpeDto {
    pub id: Uuid,
    pub titre: String,
    pub description: String,
    pub min_choix: i16,
    pub max_choix: i16,
    pub limite: Option<NaiveDate>,
    pub etat: String,
    /// Les élèves peuvent encore choisir.
    pub ouverte: bool,
    pub classes: Vec<ClasseTrvDto>,
    pub creneaux: Vec<CreneauSpeDto>,
    /// Famille : ses enfants concernés. Gestion : tous les élèves des classes.
    pub eleves: Vec<EleveSpeDto>,
    /// Élèves protégés que ce membre du personnel ne voit pas.
    #[serde(default)]
    pub masques: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcranSpeDto {
    pub administre: bool,
    pub campagnes: Vec<CampagneSpeDto>,
    pub classes: Vec<ClasseTrvDto>,
    pub personnels: Vec<PersonneTrvDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CampagneSpeBody {
    pub titre: String,
    #[serde(default)]
    pub description: String,
    pub min_choix: i16,
    pub max_choix: i16,
    pub limite: Option<NaiveDate>,
    /// `brouillon`, `ouverte` ou `close`.
    pub etat: String,
    pub classes: Vec<Uuid>,
}

/// Un créneau, ou une série : avec `duree_min`, la plage est découpée en créneaux de cette durée.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreneauxSpeBody {
    pub specialite: String,
    pub animateur_id: Option<Uuid>,
    #[serde(default)]
    pub animateur: String,
    #[serde(default)]
    pub salle: String,
    pub jour: NaiveDate,
    pub debut: String,
    pub fin: String,
    pub duree_min: Option<i32>,
    pub places: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChoixSpeBody {
    pub eleve_id: Uuid,
    pub creneau_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationSpeBody {
    pub eleve_id: Uuid,
    pub valider: bool,
}
