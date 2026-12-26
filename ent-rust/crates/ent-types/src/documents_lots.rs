//! Types JSON des envois de documents par lot (socle 7, lot D7). Aucune règle ici.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Qui viser : une classe, un niveau ou des élèves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeLotDto {
    /// `eleve.certificat_scolarite` ou `inscriptions.attestation_inscription`.
    pub nature_code: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub niveau: Option<String>,
    #[serde(default)]
    pub eleve_ids: Vec<Uuid>,
    /// Date d'envoi ; sans elle, l'envoi part tout de suite.
    #[serde(default)]
    pub programme_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveLotDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub motif_ecart: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuLotDto {
    pub prets: Vec<EleveLotDto>,
    pub ecartes: Vec<EleveLotDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotDto {
    pub id: Uuid,
    pub libelle: String,
    /// `valide` (pas encore commencé), `en_cours`, `termine`, `annule`.
    pub etat: String,
    #[serde(default)]
    pub programme_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
    pub total: i64,
    pub emis: i64,
    pub ecartes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailLotDto {
    pub lot: LotDto,
    pub ecartes: Vec<EleveLotDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreationLotDto {
    pub id: Uuid,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementLotDto {
    pub emis: usize,
    pub ecartes: usize,
    pub restants: i64,
}
