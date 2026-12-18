//! Socle 49 (paie), lot RH13a : méthode de retenue par nature d'absence, relevés d'IJSS, simulation du maintien de salaire.
//! Montants en centimes. Aucune donnée médicale (R-RH6) : des dates et des montants seulement.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Règle d'une nature d'absence du socle 15.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleAbsenceDto {
    pub nature_code: String,
    /// `heures_reelles`, `jours_ouvres` ou `jours_calendaires`.
    pub methode_retenue: String,
    /// `aucun` ou `legal`.
    pub maintien: String,
}

/// Corps de `PUT /paie/regles-absences/{nature}` (`paie.calculer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirRegleBody {
    pub methode_retenue: String,
    pub maintien: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IjssDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub montant_centimes: i64,
    pub subrogation: bool,
    /// Date de réception des IJSS par l'employeur subrogé (rapprochement) ; vide tant qu'elles ne sont pas arrivées.
    pub percue_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/salaries/{id}/ijss` (`paie.calculer`) : le relevé d'IJSS d'une période d'arrêt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirIjssBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub montant_centimes: i64,
    pub subrogation: bool,
}

/// Corps de `POST /rh/ijss/{id}/percue` (`paie.calculer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IjssPercueBody {
    pub le: NaiveDate,
}

/// Corps de `POST /paie/maintien/simulation` (`paie.calculer`) : maintien légal d'un mois d'arrêt, sans effet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulerMaintienBody {
    pub salarie_id: Uuid,
    pub annee: i32,
    pub mois: u32,
    /// Faux pour un accident du travail ou une maladie professionnelle (aucune carence).
    pub avec_carence: bool,
    /// Jours d'arrêt déjà écoulés avant ce mois dans le même arrêt (carence comprise).
    pub jours_deja: u32,
    pub jours_mois: u32,
    /// IJSS brutes du mois, si connues.
    #[serde(default)]
    pub ijss_mois_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintienDto {
    pub anciennete_annees: u32,
    /// Rémunération brute d'un jour : le mensuel sur 30 (À CONFIRMER par l'expert paie).
    pub salaire_jour_centimes: i64,
    pub jours_carence: i64,
    pub jours_taux_1: i64,
    pub jours_taux_2: i64,
    pub jours_sans_maintien: i64,
    pub garanti_centimes: i64,
    pub ijss_deduites_centimes: i64,
    pub complement_centimes: i64,
}

/// Un arrêt déclaré (RH13c) : dates et origine professionnelle ou non, seules données utiles au maintien légal. Aucune donnée médicale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArretDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub professionnel: bool,
    pub annule: bool,
}

/// Corps de `POST /rh/salaries/{id}/arrets` (`paie.calculer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerArretBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub professionnel: bool,
}
