//! Socle 44 : formes des échanges de l'astreinte technique.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesAstreinteDto {
    pub astreinte: bool,
    pub relais_minutes: i32,
    pub sms_astreinte: bool,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub numeros_utiles: Option<String>,
    #[serde(default = "oui")]
    pub rappels_retard: bool,
}

fn oui() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemaineAstreinteDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub telephone: Option<String>,
    pub sans_numero: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentChoixDto {
    pub id: Uuid,
    pub nom: String,
    pub sans_numero: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsignesDto {
    pub numeros_urgence: String,
    pub numeros_utiles: Option<String>,
    pub astreinte_active: bool,
    pub de_garde: bool,
    pub relais_minutes: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelDto {
    pub intervention_id: Uuid,
    pub lieu: Option<String>,
    pub nature: String,
    pub envoye_le: DateTime<Utc>,
    pub accuse_le: Option<DateTime<Utc>>,
    pub relais_le: Option<DateTime<Utc>>,
    pub pour_moi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeProcheDto {
    pub id: Uuid,
    pub lieu: String,
    pub nature: String,
    pub cree_le: DateTime<Utc>,
}
