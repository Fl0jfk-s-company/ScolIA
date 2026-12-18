//! Socle 49 (paie), lot RH13e : annualisation du temps de travail et régularisation. Heures en centièmes, montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnualisationDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub annule: bool,
}

/// Corps de `POST /rh/salaries/{id}/annualisations` (`paie.calculer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerAnnualisationBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// Corps de `POST /rh/annualisations/{id}/regularisation` (`paie.calculer`) : les heures réellement effectuées sur la période.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalculerRegularisationBody {
    pub heures_effectuees_centiemes: i64,
}

/// Proposition de régularisation : rien n'est appliqué au bulletin automatiquement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegularisationDto {
    pub id: Uuid,
    pub annualisation_id: Uuid,
    pub heures_effectuees_centiemes: i64,
    pub heures_dues_centiemes: i64,
    pub taux_horaire_centimes: i64,
    pub majoration_pm: i64,
    /// `a_payer`, `manque` ou `neutre`.
    pub sens: String,
    pub ecart_centiemes: i64,
    pub montant_centimes: i64,
    pub calcule_le: DateTime<Utc>,
}
