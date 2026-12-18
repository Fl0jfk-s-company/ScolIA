//! Types JSON des routes `/internat/nuits-mois*` du socle 41, lot I9a « Argent : nuits du mois » (INT-233, R-IT35).
//!
//! Des **quantités**, jamais un montant (règle du socle 24, §11) ; des causes **codées et regroupées**, jamais le motif
//! (ni exclusion, ni santé : R-IT35). Aucune règle ici : le serveur décide.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Calcul des nuits d'un mois (le premier jour du mois).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NuitsMoisCalculerDto {
    pub mois: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NuitsMoisResultatDto {
    pub mois: NaiveDate,
    /// Dernière nuit prise en compte (la veille du jour de calcul pour le mois en cours).
    pub jusqu_a: NaiveDate,
    pub eleves: i64,
    /// Versions ajoutées (première version ou valeur modifiée).
    pub nouvelles_versions: i64,
    pub inchangees: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NuitNonServieDto {
    /// `fermeture`, `stage`, `sejour_scolaire`, `absence_famille`, `decision_etablissement`, `autre`.
    pub cause: String,
    pub nombre: i16,
}

/// Quantités d'un interne pour un mois (version en vigueur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NuitsMoisDto {
    pub eleve_id: Uuid,
    pub mois: NaiveDate,
    pub version: i32,
    pub dues: i16,
    pub servies: i16,
    pub exceptionnelles: i16,
    pub non_servies: Vec<NuitNonServieDto>,
    pub jusqu_a: NaiveDate,
    pub calcule_le: DateTime<Utc>,
}
