//! Socle 44, lot RM9 : conventions de mise à disposition de locaux à des tiers (`/materiel/conventions*`) et entretien
//! préventif récurrent (`/materiel/preventif*`).

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionsReglageDto {
    /// `public` ou `prive`.
    pub secteur: String,
    pub assurance_obligatoire: bool,
    pub fin_rappel_jours: i32,
    pub preventif_anticipation_jours: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionsChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionSaisieDto {
    pub tiers_nom: String,
    #[serde(default)]
    pub tiers_contact: Option<String>,
    pub objet: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub collectivite: Option<String>,
    #[serde(default)]
    pub avis_ca_reference: Option<String>,
    #[serde(default)]
    pub assurance_reference: Option<String>,
    #[serde(default)]
    pub assurance_fin: Option<NaiveDate>,
    #[serde(default)]
    pub conditions: Option<String>,
    #[serde(default)]
    pub document_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionCreneauSaisieDto {
    pub salle_id: Uuid,
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionCreneauDto {
    pub id: Uuid,
    pub salle_id: Uuid,
    pub salle_libelle: String,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionDto {
    pub id: Uuid,
    pub saisie: ConventionSaisieDto,
    /// `brouillon`, `signee`, `resiliee` ou `expiree`.
    pub etat: String,
    pub signee_le: Option<NaiveDate>,
    pub motif_resiliation: Option<String>,
    pub version: i32,
    pub creneaux: Vec<ConventionCreneauDto>,
    /// Réservations à venir rattachées.
    pub reservations_a_venir: i64,
    /// Ce qui empêche la signature (brouillon).
    pub manques: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionsTableauDto {
    pub reglage: ConventionsReglageDto,
    pub salles: Vec<ConventionsChoixDto>,
    pub conventions: Vec<ConventionDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionVersionDto {
    pub version: i32,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionPonctuelleDto {
    pub salle_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionConflitDto {
    pub salle_libelle: String,
    pub jour: Option<NaiveDate>,
    pub motif: String,
}

/// Compte rendu d'une réservation des créneaux : rien n'est perdu en silence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionRapportDto {
    pub reservees: usize,
    pub conflits: Vec<ConventionConflitDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventifSaisieDto {
    pub libelle: String,
    #[serde(default)]
    pub bien_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_libelle: Option<String>,
    pub periodicite_jours: i32,
    pub prochaine_le: NaiveDate,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    #[serde(default)]
    pub consigne: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventifModifDto {
    pub version: i32,
    pub periodicite_jours: i32,
    pub prochaine_le: NaiveDate,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventifDto {
    pub id: Uuid,
    pub libelle: String,
    pub bien_id: Option<Uuid>,
    pub bien_libelle: Option<String>,
    pub lieu_libelle: Option<String>,
    pub periodicite_jours: i32,
    pub prochaine_le: NaiveDate,
    pub responsable_user_id: Option<Uuid>,
    pub consigne: Option<String>,
    pub actif: bool,
    pub version: i32,
    /// La demande créée pour l'échéance précédente n'est pas encore traitée.
    pub en_attente: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreventifTableauDto {
    pub plans: Vec<PreventifDto>,
    pub biens: Vec<ConventionsChoixDto>,
    pub personnes: Vec<ConventionsChoixDto>,
}
