//! Accueil dans l'établissement de l'élève resté sans lieu de stage (socle 39, STG-159) : son emploi du temps de
//! remplacement.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccueillirBody {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `classe` (suit les cours d'une autre classe), `permanence`, `travail` (consigne).
    pub mode: String,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub consigne: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccueilInterneDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub mode: String,
    pub classe: Option<String>,
    pub consigne: Option<String>,
}
