//! Socle 49 (paie), lot RH12c : du mois arrêté au calcul. Liaison des natures d'absence avec le traitement de paie.

use serde::{Deserialize, Serialize};

/// Une nature d'absence du socle 15 et son traitement de paie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiaisonAbsenceDto {
    pub nature_code: String,
    /// `non_remuneree`, `arret` ou `sans_retenue` (`conge` : ancienne valeur, refusée au calcul).
    pub traitement: String,
}

/// Corps de `PUT /paie/liaisons-absences/{nature}` (`paie.calculer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirLiaisonBody {
    pub traitement: String,
}

/// Aperçu d'un mois arrêté avant le calcul : ce qui reste à traiter (liste vide : le calcul peut partir).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuPeriodeDto {
    pub salaries_avec_variables: u32,
    pub blocages: Vec<String>,
}
