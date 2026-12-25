//! Paiements (socle 25, lot P11) : pilotage agrégé des encaissements (`docs/socles/25_PAIEMENTS.md` PAY-209). Route
//! `GET /paiements/pilotage` (`ent-api/src/paiements_pilotage.rs`). **Aucune donnée nominative** : ni foyer, ni élève, ni
//! IBAN ; seulement des totaux par mois, par motif et par tranche d'ancienneté. Un petit effectif n'est pas détaillé (seuil
//! de diffusion, voir `SEUIL_DIFFUSION`).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Sous ce nombre de pièces, le montant d'une tranche n'est pas rendu (une famille identifiable par déduction).
pub const SEUIL_DIFFUSION: i64 = 5;

/// Encaissements attendus un mois donné (`mois` = `AAAA-MM`, ou `en_retard`, ou `sans_echeance`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrevisionMoisDto {
    pub mois: String,
    pub attendu_centimes: i64,
    pub nombre_pieces: i64,
    /// Part déjà préparée en prélèvement (lot préparé, validé ou remis).
    pub dont_prelevement_centimes: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MotifRejetDto {
    pub code: String,
    pub libelle: String,
    pub nombre: i64,
}

/// Rejets, retours et remboursements d'un mois (R-transactions de P4), par date de règlement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RejetsMoisDto {
    pub mois: String,
    pub nombre: i64,
    pub montant_centimes: i64,
    pub motifs: Vec<MotifRejetDto>,
}

/// Impayés par ancienneté (jours depuis la première échéance non couverte). `montant_centimes` est `None` sous le seuil.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImpayesTrancheDto {
    /// `0-30`, `31-60`, `61-90` ou `plus_de_90`.
    pub tranche: String,
    pub nombre_pieces: i64,
    pub montant_centimes: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PilotagePaiementsDto {
    pub jour: NaiveDate,
    pub previsionnel: Vec<PrevisionMoisDto>,
    pub rejets: Vec<RejetsMoisDto>,
    pub impayes: Vec<ImpayesTrancheDto>,
    pub total_impaye_centimes: i64,
    pub seuil_diffusion: i64,
}
