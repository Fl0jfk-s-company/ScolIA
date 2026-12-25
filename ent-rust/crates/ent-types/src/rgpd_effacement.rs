//! Effacement accordé à une demande de droit (socle 27, palier G12) : préparé par une personne, validé par une autre.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Une donnée de l'élève que l'établissement peut effacer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffacementPropositionDto {
    pub code: String,
    pub libelle: String,
    /// Ce que l'effacement change, en clair.
    pub effet: String,
    pub nombre: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffacementLigneDto {
    pub code: String,
    pub libelle: String,
    /// `a_executer`, `execute`, `refuse`, `echec` ou `annule`.
    pub etat: String,
    pub raison: Option<String>,
    pub prepare_par: Option<String>,
    pub prepare_par_moi: bool,
    pub valide_par: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
    pub execute_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffacementVueDto {
    /// Pourquoi rien ne peut être effacé aujourd'hui (gel, autre demande, droit non accordé).
    pub blocage: Option<String>,
    pub propositions: Vec<EffacementPropositionDto>,
    pub lignes: Vec<EffacementLigneDto>,
    pub peut_valider: bool,
    pub peut_annuler: bool,
    /// Ce qui se conserve malgré la demande, et pourquoi.
    pub conserve: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparerEffacementReq {
    pub codes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerEffacementReq {
    pub motif: String,
}
