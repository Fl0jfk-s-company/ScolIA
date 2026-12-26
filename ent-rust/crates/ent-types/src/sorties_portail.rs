//! Sorties des élèves au portail (socle 14) : demandes exceptionnelles et contrôle, routes `/vs/sorties/*`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeSortiePortailDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_label: Option<String>,
    pub jour: NaiveDate,
    /// `matin`, `midi` ou `soir`.
    pub creneau: String,
    pub motif: String,
    pub statut: String,
    #[serde(default)]
    pub decision_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlePortailDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_label: Option<String>,
    pub jour: NaiveDate,
    pub creneau: String,
    pub verdict: String,
    pub source: String,
    pub motif: String,
}
