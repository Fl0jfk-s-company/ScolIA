//! Socle 49 (paie), lot RH13b : indemnité de congés payés et provision. Montants en centimes, jours en millièmes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /rh/salaries/{id}/indemnite-conges` (`paie.calculer`) : `annee_reference` = année du 1er juin de la période de
/// référence (juin N à mai N+1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalculerIndemniteCongesBody {
    pub annee_reference: i32,
    pub jours_pris_milli: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndemniteCongesDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub ref_debut: NaiveDate,
    pub ref_fin: NaiveDate,
    pub brut_reference_centimes: i64,
    pub jours_pris_milli: i64,
    pub maintien_centimes: i64,
    pub dixieme_centimes: i64,
    pub retenu_centimes: i64,
    /// `maintien` ou `dixieme`.
    pub base_retenue: String,
}

/// Corps de `POST /paie/employeurs/{id}/provision-conges` (`paie.calculer`) : le taux de charges patronales est une décision de
/// l'employeur (À CONFIRMER par l'expert paie).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalculerProvisionBody {
    pub au: NaiveDate,
    pub taux_charges_pm: i64,
}

/// Provision agrégée d'un employeur : aucune ligne par personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisionCongesDto {
    pub id: Uuid,
    pub employeur_id: Uuid,
    pub au: NaiveDate,
    pub nb_salaries: i32,
    pub jours_milli: i64,
    pub indemnites_centimes: i64,
    pub taux_charges_pm: i64,
    pub charges_centimes: i64,
    pub calcule_le: DateTime<Utc>,
}
