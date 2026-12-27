//! Incidents d'un stage (socle 39, lot ST3) : suspension, interruption, rupture, jour au lycée, accident,
//! interdiction de l'organisme et alerte « ni en entreprise ni au lycée ».

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MOTIFS_SUSPENSION: [(&str, &str); 5] = [
    ("danger", "Danger pour l'élève"),
    ("violence_harcelement", "Violence ou harcèlement"),
    ("accident", "Accident"),
    ("conditions_travail", "Conditions d'accueil"),
    ("autre", "Autre"),
];

pub const MOTIFS_INTERRUPTION: [(&str, &str); 4] = [
    ("indisponibilite_eleve", "Élève indisponible"),
    ("fermeture_organisme", "Fermeture de l'organisme"),
    ("evenement_familial", "Événement familial"),
    ("autre", "Autre"),
];

pub const MOTIFS_RUPTURE: [(&str, &str); 8] = [
    ("comportement_eleve", "Comportement de l'élève"),
    ("manquement_organisme", "Manquement de l'organisme"),
    ("securite", "Sécurité"),
    ("violence_harcelement", "Violence ou harcèlement"),
    ("fermeture_organisme", "Fermeture de l'organisme"),
    ("commun_accord", "Accord commun"),
    ("abandon", "Abandon"),
    ("autre", "Autre"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArretStageDto {
    /// `suspension`, `interruption` ou `rupture`.
    pub type_arret: String,
    pub du: NaiveDate,
    /// Dernier jour arrêté ; `None` : en cours, ou rupture.
    pub au: Option<NaiveDate>,
    /// Absent pour qui n'a pas à connaître le motif.
    pub motif_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccidentStageDto {
    pub id: Uuid,
    pub survenu_le: NaiveDate,
    pub connu_le: NaiveDate,
    /// `organisme`, `trajet` ou `autre`.
    pub lieu: String,
    /// `organisme` (copie de sa déclaration attendue) ou `etablissement` (accident scolaire).
    pub circuit: String,
    pub echeance: NaiveDate,
    pub piece_recue_le: Option<NaiveDate>,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IncidentsStageDto {
    pub etat: String,
    pub arrets: Vec<ArretStageDto>,
    pub jours_au_lycee: Vec<NaiveDate>,
    pub accidents: Vec<AccidentStageDto>,
    /// Jours ouvrés du stage perdus par les arrêts : à rattraper.
    pub jours_a_rattraper: u32,
    pub organisme_interdit: bool,
    /// Si l'organisme est interdit : les autres stages à venir ou en cours chez lui.
    pub autres_stages: Vec<String>,
    pub peut_jour_lycee: bool,
    pub peut_suspendre: bool,
    pub peut_interrompre: bool,
    pub peut_reprendre: bool,
    pub peut_rompre: bool,
    pub peut_accident: bool,
    pub peut_interdire: bool,
}

/// Suspension (`date` ignorée : immédiate), interruption (premier jour arrêté), rupture (date d'effet).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArretStageBody {
    pub motif_code: String,
    #[serde(default)]
    pub date: Option<NaiveDate>,
}

/// Reprise (premier jour de retour en entreprise) ou jour au lycée ou réception d'une pièce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JourStageBody {
    pub jour: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccidentStageBody {
    pub survenu_le: NaiveDate,
    /// Jour où l'établissement l'a appris (aujourd'hui si absent).
    #[serde(default)]
    pub connu_le: Option<NaiveDate>,
    pub lieu: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterdireOrganismeStageBody {
    pub motif_texte: String,
}

/// Absence signalée par le tuteur, et l'élève n'est pointé présent à aucun appel ce jour-là.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlerteIntrouvableDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub jour: NaiveDate,
}
