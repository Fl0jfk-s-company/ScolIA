//! Recours contre une décision d'inscription (INS-66).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoursDto {
    pub id: Uuid,
    pub recu_le: NaiveDate,
    pub auteur: String,
    pub objet: String,
    pub reponse_avant: NaiveDate,
    pub reponse: Option<String>,
    pub repondu_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoursBody {
    pub recu_le: NaiveDate,
    pub auteur: String,
    pub objet: String,
    /// Trente jours après la réception si absent.
    #[serde(default)]
    pub reponse_avant: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReponseRecoursBody {
    pub reponse: String,
}
