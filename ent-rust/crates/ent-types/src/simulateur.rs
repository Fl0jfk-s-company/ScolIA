//! Simulateur d'effectifs et de moyens. Heures hebdomadaires en **centièmes**, taux en points de base, argent en
//! centimes, effectifs projetés en élèves arrondis. Aucun nom d'élève ni de professeur.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimNiveauDto {
    pub niveau_id: Uuid,
    #[serde(default)]
    pub libelle: String,
    pub effectif_base: i64,
    pub divisions_base: i64,
    pub heures_base_centiemes: i64,
    #[serde(default)]
    pub niveau_suivant_id: Option<Uuid>,
    pub taux_montee_bp: i64,
    pub taux_redoublement_bp: i64,
    pub entrants_annuels: i64,
    pub eleves_par_division: i64,
    pub heures_par_division_centiemes: i64,
    /// `calculee` (historique), `defaut` (pas assez de recul) ou `saisie`.
    pub origine: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimAjustementDto {
    /// 1 = l'année qui suit l'année de base.
    pub annee_rang: u32,
    pub niveau_id: Uuid,
    /// `eleves`, `divisions` ou `heures` (heures entières).
    pub genre: String,
    pub valeur: i64,
    #[serde(default)]
    pub libelle: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimBudgetDto {
    pub recette_par_eleve_centimes: i64,
    pub cout_par_division_centimes: i64,
    pub cout_heure_annuelle_centimes: i64,
    pub evolution_pct: i64,
}

/// Point de départ tiré de la base, lecture seule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimDepartDto {
    pub annee_id: Uuid,
    pub annee_libelle: String,
    pub niveaux: Vec<SimNiveauDto>,
    pub services_sans_heures: i64,
    pub classes_sans_niveau: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimScenarioResume {
    pub id: Uuid,
    pub libelle: String,
    pub annee_libelle: String,
    pub horizon: u32,
    pub reference: bool,
    pub archive: bool,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimCelluleDto {
    pub effectif: i64,
    pub divisions: i64,
    pub heures_centiemes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimAnneeDto {
    /// 0 = année de base.
    pub rang: u32,
    /// Un par niveau du scénario, dans le même ordre.
    pub niveaux: Vec<SimCelluleDto>,
    pub total: SimCelluleDto,
    /// Écarts par rapport à l'année de base.
    pub ecart_divisions: i64,
    pub ecart_heures_centiemes: i64,
    /// Postes correspondant à l'écart d'heures, en centièmes de poste.
    pub ecart_postes_centiemes: i64,
    /// Estimation (recettes moins coûts) ; absente sans le droit ou sans hypothèses d'argent.
    #[serde(default)]
    pub estimation_centimes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimMatiereDto {
    pub matiere: String,
    pub heures_actuelles_centiemes: i64,
    /// Heures projetées la dernière année de l'horizon.
    pub heures_projetees_centiemes: i64,
    pub ecart_postes_centiemes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimScenarioDto {
    #[serde(flatten)]
    pub resume: SimScenarioResume,
    pub note: String,
    pub heures_poste: i64,
    pub marge_heures_pct: i64,
    pub niveaux: Vec<SimNiveauDto>,
    pub ajustements: Vec<SimAjustementDto>,
    /// Absent sans le droit financier (ou non saisi).
    #[serde(default)]
    pub budget: Option<SimBudgetDto>,
    /// Vrai si le lecteur peut lire et saisir l'argent.
    pub argent_visible: bool,
    pub annees: Vec<SimAnneeDto>,
    pub matieres: Vec<SimMatiereDto>,
    pub services_sans_heures: i64,
    pub classes_sans_niveau: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerScenarioBody {
    pub libelle: String,
    /// Année de base ; l'année courante à défaut.
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    #[serde(default)]
    pub horizon: Option<u32>,
}

/// Remplace hypothèses, ajustements et argent en une fois. `version` = celle qui a été lue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierScenarioBody {
    pub version: i32,
    pub libelle: String,
    #[serde(default)]
    pub note: String,
    pub horizon: u32,
    #[serde(default)]
    pub reference: bool,
    pub heures_poste: i64,
    #[serde(default)]
    pub marge_heures_pct: i64,
    pub niveaux: Vec<SimNiveauDto>,
    #[serde(default)]
    pub ajustements: Vec<SimAjustementDto>,
    #[serde(default)]
    pub budget: Option<SimBudgetDto>,
}
