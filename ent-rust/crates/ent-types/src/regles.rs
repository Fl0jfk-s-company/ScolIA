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
    /// `tache` (défaut) ou `information` : informer la direction sans créer de tâche.
    #[serde(default)]
    pub effet: Option<String>,
    /// Titre de la tâche ou de l'information ; vide : celui du modèle.
    #[serde(default)]
    pub titre: Option<String>,
    /// Seconde condition, à remplir en même temps (le code est celui d'un autre modèle).
    #[serde(default)]
    pub et_aussi: Option<ConditionCombinee>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionCombinee {
    pub recette: String,
    pub seuil: i64,
    pub jours: u16,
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
    /// Envois automatiques retenus pendant la suspension. La sécurité (absence non justifiée, danger, alertes, codes
    /// de connexion) et les messages écrits par une personne partent toujours.
    #[serde(default = "oui")]
    pub relances: bool,
    #[serde(default = "oui")]
    pub rappels: bool,
    #[serde(default = "oui")]
    pub resumes: bool,
}

fn oui() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GelReglesDto {
    pub motif: String,
    pub jusqu_au: chrono::NaiveDate,
    #[serde(default)]
    pub relances: bool,
    #[serde(default)]
    pub rappels: bool,
    #[serde(default)]
    pub resumes: bool,
}

/// Envois que la suspension a retenus et qui attendent une décision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvoisRetenusDto {
    pub relances: i64,
    pub rappels: i64,
    pub resumes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageReglesDto {
    pub recettes: Vec<RecetteRegleDto>,
    /// Codes de niveau de l'établissement, dans l'ordre.
    pub niveaux: Vec<String>,
    pub regles: Vec<RegleDto>,
    pub gel: Option<GelReglesDto>,
    #[serde(default)]
    pub retenus: EnvoisRetenusDto,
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

/// Bilan d'une règle pour un mois (socle 31, AU10) : des comptes, jamais un nom.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanMoisDto {
    /// `AAAA-MM`.
    pub mois: String,
    pub effets: i64,
    pub faites: i64,
    pub non_pertinentes: i64,
    pub revisions: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRegleDto {
    pub regle_id: Uuid,
    pub titre: String,
    pub archivee: bool,
    /// Les douze derniers mois, du plus ancien au plus récent (mois sans activité compris).
    pub mois: Vec<BilanMoisDto>,
    /// La règle agit mais presque personne ne s'en sert (moins d'une tâche sur dix traitée) : à revoir ou archiver.
    pub a_revoir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanReglesDto {
    pub regles: Vec<BilanRegleDto>,
    /// Durée du journal nominatif, en jours ; les comptes par mois sont gardés au-delà.
    pub journal_jours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourRegleBody {
    /// `non_pertinente` (la tâche est retirée) ou `revision` (le propriétaire de la règle est prévenu).
    pub nature: String,
    /// `deja_traite`, `donnee_fausse`, `pas_concerne`, `trop_frequent` ou `autre`.
    pub motif: String,
}
