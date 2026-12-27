//! Socle 31 : règles de l'établissement (`/regles/*`). Une règle crée des tâches pour le personnel, rien d'autre, et reste
//! éteinte tant qu'une seconde personne ne l'a pas validée.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une recette prête à régler : seuil et période modifiables, tout le reste est fixé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecetteRegleDto {
    pub code: String,
    pub titre: String,
    pub description: String,
    pub seuil_defaut: i64,
    pub jours_defaut: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NouvelleRegleBody {
    pub recette: String,
    pub seuil: i64,
    /// Nombre de jours regardés en arrière.
    pub jours: u16,
    /// Code de niveau (« 6E ») ; absent : tout l'établissement.
    #[serde(default)]
    pub niveau: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleDto {
    pub id: Uuid,
    pub version_id: Uuid,
    pub titre: String,
    /// `brouillon`, `active` ou `suspendue`.
    pub etat: String,
    /// La règle en français, construite par le serveur.
    pub phrase: String,
    /// La personne connectée l'a rédigée : elle ne peut pas la valider.
    pub redigee_par_moi: bool,
    /// Tâches créées par la règle depuis trente jours.
    pub effets_30_jours: i64,
    /// Parmi elles, les tâches traitées (« faites »).
    pub faites_30_jours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveSimuleDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub fois: u32,
}

/// Ce que la règle aurait fait sur les quatre dernières semaines. Rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationRegleDto {
    pub jours: u32,
    pub taches: u32,
    pub eleves: Vec<EleveSimuleDto>,
    pub pic_par_jour: u32,
    pub avertissements: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionRegleDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub le: chrono::DateTime<chrono::Utc>,
    pub pourquoi: String,
}

/// Élève mis à part d'une règle (correction à la main).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusionRegleDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub jusqu_au: Option<chrono::NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExclureEleveBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub jusqu_au: Option<chrono::NaiveDate>,
}

/// Suspension de toutes les règles (deuil, événement grave…), quatorze jours au plus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GelReglesBody {
    /// `deuil`, `evenement_grave`, `greve`, `fermeture`, `autre`.
    pub motif: String,
    pub jours: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GelReglesDto {
    pub motif: String,
    pub jusqu_au: chrono::NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageReglesDto {
    pub recettes: Vec<RecetteRegleDto>,
    /// Codes de niveau de l'établissement, dans l'ordre.
    pub niveaux: Vec<String>,
    pub regles: Vec<RegleDto>,
    pub gel: Option<GelReglesDto>,
    pub peut_creer: bool,
    pub peut_valider: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieDto {
    pub id: Uuid,
    pub libelle: String,
    pub depuis: chrono::NaiveDate,
    pub prise: bool,
    /// Mise de côté jusqu'à cette date.
    pub ignoree_jusqu_au: Option<chrono::NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDto {
    pub code: String,
    pub titre: String,
    pub actif: bool,
    pub anomalies: Vec<AnomalieDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VigilanceEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    /// Les faits constatés sur quatre semaines, en clair : jamais de score.
    pub faits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageControlesDto {
    pub controles: Vec<ControleDto>,
    pub peut_regler: bool,
    pub peut_regler_vigilance: bool,
    pub vigilance_active: bool,
    pub seuil_retards: i32,
    pub seuil_absences: i32,
    pub vigilance: Vec<VigilanceEleveDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IgnorerAnomalieBody {
    /// `normal_ici`, `en_cours`, `autre`.
    pub motif: String,
    pub jours: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerVigilanceBody {
    pub actif: bool,
    pub seuil_retards: i32,
    pub seuil_absences: i32,
    /// Obligatoires pour activer.
    #[serde(default)]
    pub analyse_impact_faite: bool,
    #[serde(default)]
    pub familles_informees: bool,
}
