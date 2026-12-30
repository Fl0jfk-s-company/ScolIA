//! Tableau « demain » de la vie scolaire (socle 10, lot T4) : ce que l'écran lit de
//! `GET /edt/demain`.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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

/// « Maintenant » pour un élève : sa séance en cours, « pas de cours », ou « indisponible » sans raison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "etat", rename_all = "snake_case")]
pub enum MaintenantDto {
    EnCours {
        matiere: String,
        classe: String,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    },
    PasDeCours,
    Indisponible,
}

/// Présence d'un personnel : disponible ou non, jamais « absent » ni où il est.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceDto {
    pub present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveSansCoursDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleveLocalisationDto {
    pub lecteur_user_id: Uuid,
    #[serde(default)]
    pub lecteur_nom: Option<String>,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub lectures: i64,
    pub indisponibles: i64,
    pub derniere: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangementAConfirmerDto {
    pub modification_id: Uuid,
    pub type_changement: String,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere_libelle: String,
    #[serde(default)]
    pub salle: Option<String>,
    #[serde(default)]
    pub vu_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffichageHallDto {
    pub id: Uuid,
    pub libelle: String,
    pub cree_le: DateTime<Utc>,
    #[serde(default)]
    pub revoque_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffichageCreeDto {
    pub affichage: AffichageHallDto,
    pub jeton: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneHallDto {
    pub classe: String,
    pub matiere_libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub etat: String,
    #[serde(default)]
    pub salle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcranHallDto {
    pub jour: NaiveDate,
    pub lignes: Vec<LigneHallDto>,
}
