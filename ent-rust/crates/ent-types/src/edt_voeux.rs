//! Campagne de vœux des professeurs (socle 10, lot T6, EDT-140 à 146). Mêmes noms de champs
//! que `ent-db::edt_voeux`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneVoeuxDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    pub consignes: String,
    pub plafond: i16,
    /// `brouillon` | `ouverte` | `close`.
    pub etat: String,
    #[serde(default)]
    pub limite_le: Option<NaiveDate>,
    #[serde(default)]
    pub ouverte_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub close_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub derniere_relance_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleCampagneVoeuxBody {
    pub annee_id: Uuid,
    pub libelle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consignes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plafond: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limite_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoeuEdtDto {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub agent_user_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub creneau_code: Option<String>,
    #[serde(default)]
    pub creneau_fin_code: Option<String>,
    #[serde(default)]
    pub demi_journee: Option<String>,
    #[serde(default)]
    pub valeur: Option<i16>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    pub priorite: i16,
    #[serde(default)]
    pub motif_code: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
    pub statutaire: bool,
    /// `en_attente` | `accepte_dur` | `souple` | `refuse`.
    pub arbitrage: String,
    #[serde(default)]
    pub reponse: Option<String>,
    #[serde(default)]
    pub satisfaction: Option<String>,
    #[serde(default)]
    pub raison_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoeuEdtBody {
    pub nature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jour_semaine: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creneau_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creneau_fin_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demi_journee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valeur: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salle_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priorite: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArbitrageVoeuBody {
    /// `accepte_dur` | `souple` | `refuse`.
    pub decision: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceVoeuxDto {
    pub concernes: i64,
    pub repondants: i64,
    pub retardataires: Vec<Uuid>,
    #[serde(default)]
    pub retardataires_noms: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandePlageDto {
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub demi_journee: Option<String>,
    #[serde(default)]
    pub creneau_code: Option<String>,
    pub nature: String,
    pub nb: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAgentVoeuxDto {
    pub agent_user_id: Uuid,
    #[serde(default)]
    pub nom: String,
    pub nb_voeux: i64,
    pub nb_statutaires: i64,
    pub nb_en_attente: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContradictionVoeuxDto {
    pub agent_user_id: Uuid,
    pub voeu_a: Uuid,
    pub voeu_b: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseVoeuxDto {
    pub campagne: CampagneVoeuxDto,
    pub concernes: i64,
    pub repondants: i64,
    pub en_attente: i64,
    pub plages_demandees: Vec<DemandePlageDto>,
    pub par_agent: Vec<LigneAgentVoeuxDto>,
    pub contradictions: Vec<ContradictionVoeuxDto>,
}
