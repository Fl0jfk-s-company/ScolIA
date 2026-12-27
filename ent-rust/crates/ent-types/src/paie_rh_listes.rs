//! Socle 49 (paie) : listes nommées nécessaires aux écrans RH (statut, états aux payeurs, contrats publics,
//! collectivité). Un nom, une nature, des dates : jamais de montant, d'identifiant national ni de donnée médicale.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un engagement et le nom de l'agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagementNommeDto {
    pub engagement_id: Uuid,
    pub agent_id: Uuid,
    pub nom: String,
    pub nature: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Le nom d'un élève accompagné par un AESH.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveNommeDto {
    pub eleve_id: Uuid,
    pub nom: String,
}
