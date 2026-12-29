//! Avenants à la convention de stage (socle 39, `39_STAGES.md` §19.9 : STG-220 à STG-224 ; NST-19).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderAvenantBody {
    #[serde(default)]
    pub nouveau_du: Option<NaiveDate>,
    #[serde(default)]
    pub nouveau_au: Option<NaiveDate>,
    #[serde(default)]
    pub nouveau_tuteur_contact_id: Option<Uuid>,
    /// Ce qui change et pourquoi (les horaires se décrivent ici).
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeciderAvenantBody {
    pub accepter: bool,
    #[serde(default)]
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignerAvenantBody {
    pub signe_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvenantStageDto {
    pub id: Uuid,
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: Option<String>,
    pub origine: String,
    pub nouveau_du: Option<NaiveDate>,
    pub nouveau_au: Option<NaiveDate>,
    pub nouveau_tuteur: Option<String>,
    pub motif: String,
    /// `demande`, `refuse`, `a_signer` (papier à signer après le départ), `applique`, `annule`.
    pub etat: String,
    pub reponse: Option<String>,
    pub cree_le: NaiveDate,
    pub signe_le: Option<NaiveDate>,
}
