//! Offres et candidatures de stage (socle 39, lot ST1, `39_STAGES.md` §11.2 et §11.3 : STG-140 à STG-149).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerOffreBody {
    /// Organisme du carnet (personnel) ; sinon `organisme_propose`.
    #[serde(default)]
    pub entreprise_id: Option<Uuid>,
    #[serde(default)]
    pub organisme_propose: Option<String>,
    #[serde(default)]
    pub commune: Option<String>,
    pub intitule: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub conditions: Option<String>,
    #[serde(default)]
    pub dispositif_code: Option<String>,
    pub places: u32,
    #[serde(default)]
    pub du: Option<NaiveDate>,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeciderOffreBody {
    /// `publier`, `refuser`, `clore`.
    pub decision: String,
    /// Obligatoire à la publication d'une offre sans organisme du carnet.
    #[serde(default)]
    pub entreprise_id: Option<Uuid>,
    #[serde(default)]
    pub motif: Option<String>,
}

/// Offre lue : jamais de coordonnées d'un contact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffreStageDto {
    pub id: Uuid,
    pub intitule: String,
    pub organisme: String,
    pub entreprise_id: Option<Uuid>,
    pub commune: Option<String>,
    pub description: Option<String>,
    pub conditions: Option<String>,
    pub dispositif_code: Option<String>,
    pub places: u32,
    pub places_restantes: u32,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    pub motif: Option<String>,
    /// Candidatures en cours (équipe seulement).
    pub candidatures: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidaterBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatCandidatureBody {
    /// `vue`, `entretien`, `acceptee`, `refusee`, `retiree`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatureStageDto {
    pub id: Uuid,
    pub offre_id: Uuid,
    pub intitule: String,
    pub organisme: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub message: Option<String>,
    pub etat: String,
    pub cree_le: NaiveDate,
    pub stage_id: Option<Uuid>,
}
