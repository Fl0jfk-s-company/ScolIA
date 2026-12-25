//! Suivi des agents : habilitations à renouveler et liste de contrôle d'arrivée.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `GET /personnels/habilitations` : une qualification en cours d'un agent en activité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabilitationDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub code: String,
    pub precision: Option<String>,
    pub obtenue_le: Option<NaiveDate>,
    pub valable_jusqu_au: Option<NaiveDate>,
    /// Jours avant expiration, comptés au jour de l'établissement ; négatif : expirée.
    pub jours_restants: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointArriveeDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArriveeDto {
    pub agent_id: Uuid,
    pub agent_nom: String,
    /// Début de l'engagement qui fait de cette personne un arrivant.
    pub du: NaiveDate,
    /// Points déjà faits.
    pub faits: Vec<Uuid>,
}

/// `GET /personnels/arrivees` : les points à faire et les arrivants (engagement commencé depuis moins de quatre
/// mois, ou à venir).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArriveesDto {
    pub points: Vec<PointArriveeDto>,
    pub arrivants: Vec<ArriveeDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PointArriveeBody {
    pub libelle: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CocherArriveeBody {
    pub point_id: Uuid,
    pub fait: bool,
}
