//! Socle 49 (paie), lot RH19b : journal de paie et taxe sur les salaires. Montants en centimes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une ligne du journal : le total d'une rubrique pour tous les bulletins du calcul.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalLigneDto {
    pub rubrique: String,
    /// `gain`, `cotisation`, `reduction`, `non_soumis` ou `retenue`.
    pub nature: String,
    pub montant_sal_centimes: i64,
    pub montant_pat_centimes: i64,
}

/// Le journal de paie d'un calcul validé : totaux par rubrique, égaux aux bulletins par construction (aucune saisie).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalPaieDto {
    pub calcul_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub nb_bulletins: i32,
    pub brut_centimes: i64,
    pub cotisations_sal_centimes: i64,
    pub cotisations_pat_centimes: i64,
    pub pas_centimes: i64,
    pub net_a_payer_centimes: i64,
    pub cout_employeur_centimes: i64,
    pub lignes: Vec<JournalLigneDto>,
    /// Écarts à examiner entre les lignes et les totaux des bulletins (vide si tout concorde).
    pub controles: Vec<String>,
}

/// Corps de `POST /paie/employeurs/{id}/taxe-salaires` (`paie.calculer`) : le coefficient d'assujettissement est une décision de
/// l'employeur (À CONFIRMER par l'expert paie ou comptable).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalculerTaxeSalairesBody {
    pub annee: i32,
    pub coefficient_pm: i64,
}

/// Taxe sur les salaires d'un employeur pour une année, agrégée : aucune ligne par personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaxeSalairesDto {
    pub id: Uuid,
    pub employeur_id: Uuid,
    pub annee: i32,
    pub nb_salaries: i32,
    pub brut_annuel_centimes: i64,
    pub coefficient_pm: i64,
    pub base_centimes: i64,
    pub taxe_brute_centimes: i64,
    pub abattement_centimes: i64,
    pub taxe_centimes: i64,
    pub calcule_le: DateTime<Utc>,
}
