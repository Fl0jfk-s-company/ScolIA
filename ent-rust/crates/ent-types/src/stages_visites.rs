//! Visites et contacts de suivi d'un stage (socle 39, lot ST4, `39_STAGES.md` §13.5).
//!
//! `type_visite` : `debut` (prise de contact), `suivi`, `rencontre` (référent, élève, tuteur), `evaluation`,
//! `supplementaire` (difficulté, motif exigé). `modalite` : `sur_place`, `telephone`, `visio`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisiteStageDto {
    pub id: Uuid,
    pub type_visite: String,
    pub modalite: String,
    /// `prevue`, `faite`, `annulee`.
    pub statut: String,
    pub prevue_le: NaiveDate,
    pub faite_le: Option<NaiveDate>,
    pub motif_supplement: Option<String>,
    pub motif_distance: Option<String>,
    pub motif_annulation: Option<String>,
    /// Interne : vide pour qui ne fait que consulter les stages.
    pub compte_rendu: Option<String>,
    pub presence_constatee: Option<bool>,
    pub securite_ok: Option<bool>,
    pub en_retard: bool,
}

/// Évaluation de l'accueil par le référent : 1 (insuffisant) à 4 (très bien).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccueilStageDto {
    pub encadrement: i16,
    pub securite: i16,
    pub activites: i16,
    #[serde(default)]
    pub commentaire: Option<String>,
}

/// Un autre stage du même élève, avec ses visites.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoriqueSuiviStageDto {
    pub stage_id: Uuid,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub visites: Vec<VisiteStageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisitesStageDto {
    pub visites: Vec<VisiteStageDto>,
    /// Contacts exigés ni prévus ni faits : `debut`, `rencontre`.
    pub manquantes: Vec<String>,
    pub accueil: Option<AccueilStageDto>,
    pub historique: Vec<HistoriqueSuiviStageDto>,
    /// Référent, `stages.preparer` ou direction.
    pub peut_agir: bool,
}

/// Une visite à faire ; sans `visite_id`, un contact exigé que personne n'a encore prévu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisiteAFaireDto {
    pub stage_id: Uuid,
    pub visite_id: Option<Uuid>,
    pub eleve: String,
    pub organisme: String,
    pub code_postal: Option<String>,
    pub commune: Option<String>,
    pub type_visite: String,
    pub modalite: String,
    pub prevue_le: Option<NaiveDate>,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanifierVisiteStageBody {
    pub type_visite: String,
    pub modalite: String,
    pub prevue_le: NaiveDate,
    /// Difficulté (visite supplémentaire) ou raison de l'échange à distance.
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteRenduVisiteBody {
    /// Aujourd'hui si absent.
    #[serde(default)]
    pub faite_le: Option<NaiveDate>,
    pub compte_rendu: String,
    #[serde(default)]
    pub presence_constatee: Option<bool>,
    #[serde(default)]
    pub securite_ok: Option<bool>,
}

/// Remplacer une visite par un échange à distance (`telephone`, `visio`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemplacerVisiteStageBody {
    pub modalite: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerVisiteStageBody {
    pub motif: String,
}
