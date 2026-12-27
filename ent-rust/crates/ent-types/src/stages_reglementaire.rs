//! Socle 39 (stages), lot ST2 : contrôles réglementaires (dérogations, aptitude, habilitation, gratification,
//! travail de nuit, parapheur). **Aucune donnée médicale** : l'avis d'aptitude ne porte que oui / non / à revoir.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Avis d'aptitude (code, libellé).
pub const AVIS_APTITUDE: [(&str, &str); 3] = [
    ("oui", "Apte"),
    ("non", "Non apte"),
    ("a_revoir", "À revoir"),
];

/// STG-104 : déclaration de dérogation « travaux réglementés » de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerogationEtabDto {
    pub id: Uuid,
    pub declaree_le: NaiveDate,
    pub formations: String,
    pub lieux: String,
    pub reference: Option<String>,
    /// Dernier jour couvert (3 ans).
    pub echeance: NaiveDate,
    pub en_cours: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarerDerogationBody {
    pub declaree_le: NaiveDate,
    pub formations: String,
    pub lieux: String,
    #[serde(default)]
    pub reference: Option<String>,
}

/// Minimum horaire de gratification à partir d'une date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GratificationMinimumDto {
    pub depuis: NaiveDate,
    /// 0 : référence fournie par ScolIA ; au-delà : version saisie par l'établissement.
    pub version: i32,
    pub horaire_min_centimes: i32,
    pub source: String,
    /// La ligne qui s'applique aujourd'hui.
    pub en_vigueur: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleGratificationBody {
    pub depuis: NaiveDate,
    pub horaire_min_centimes: i32,
    pub source: String,
}

/// `PUT /stages/dossiers/{id}/reglementaire` : remplace les compléments réglementaires du stage.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierReglementBody {
    pub version: i32,
    #[serde(default)]
    pub travaux_description: Option<String>,
    /// STG-171 : date de la déclaration de dérogation de l'organisme.
    #[serde(default)]
    pub derogation_organisme_le: Option<NaiveDate>,
    #[serde(default)]
    pub habilitation_requise: bool,
    /// Clause de gratification (montant horaire en centimes).
    #[serde(default)]
    pub gratification_horaire_centimes: Option<i32>,
    /// STG-189 : minutes par semaine accordées en plus par l'inspection du travail (300 au plus).
    #[serde(default)]
    pub derogation_duree_minutes: i16,
    #[serde(default)]
    pub derogation_duree_reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AptitudeStageDto {
    pub id: Uuid,
    pub stage_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub travaux_description: Option<String>,
    pub demandee_le: NaiveDate,
    pub avis: Option<String>,
    pub rendu_le: Option<NaiveDate>,
    pub valide_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RendreAptitudeBody {
    /// `oui`, `non` ou `a_revoir`.
    pub avis: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabilitationStageDto {
    pub id: Uuid,
    pub titre: String,
    pub delivree_le: NaiveDate,
    pub valide_jusqu_au: Option<NaiveDate>,
    pub carnet_formation: bool,
    pub copie_reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjouterHabilitationBody {
    pub titre: String,
    pub delivree_le: NaiveDate,
    #[serde(default)]
    pub valide_jusqu_au: Option<NaiveDate>,
    pub carnet_formation: bool,
    #[serde(default)]
    pub copie_reference: Option<String>,
}

/// STG-193 : dérogation d'une exigence **non légale** (`periode`, `activites`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerogerExigenceBody {
    pub code: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementStageDto {
    pub stage_id: Uuid,
    pub version: i32,
    pub travaux_description: Option<String>,
    pub derogation_organisme_le: Option<NaiveDate>,
    pub habilitation_requise: bool,
    pub gratification_horaire_centimes: Option<i32>,
    pub derogation_duree_minutes: i16,
    pub derogation_duree_reference: Option<String>,
    pub nuit_autorisee_le: Option<NaiveDate>,
    pub aptitudes: Vec<AptitudeStageDto>,
    pub habilitations: Vec<HabilitationStageDto>,
    /// STG-343 : `faible`, `moyen` ou `eleve`.
    pub risque_niveau: String,
    pub risque_facteurs: Vec<String>,
}

/// STG-343 : une ligne du parapheur (conventions à valider ou à signer).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParapheurStageDto {
    pub stage_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub organisme: Option<String>,
    pub du: Option<NaiveDate>,
    pub etat: String,
    pub risque_niveau: String,
    pub risque_facteurs: Vec<String>,
}
