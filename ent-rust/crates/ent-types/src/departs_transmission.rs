//! INS-74 (R-I20) : transmission du dossier scolaire à l'établissement d'accueil. Liste fermée de contenus (documents de
//! scolarité seulement, jamais santé ni suivi social), lien court ou papier, bordereau conservé.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Durée de validité du lien remis à l'établissement d'accueil.
pub const JOURS_LIEN_TRANSMISSION: i64 = 7;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentTransmissibleDto {
    pub id: Uuid,
    pub titre: String,
    pub nature: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionBody {
    /// Établissement destinataire, tel qu'il figure au bordereau.
    pub destinataire: String,
    /// Obligatoire pour l'envoi par lien.
    #[serde(default)]
    pub email: Option<String>,
    /// `lien` ou `papier`.
    pub mode: String,
    pub documents: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionDto {
    pub id: Uuid,
    pub destinataire: String,
    pub mode: String,
    pub titres: Vec<String>,
    pub cree_le: DateTime<Utc>,
    pub expire_le: Option<DateTime<Utc>>,
    pub consultee_le: Option<DateTime<Utc>>,
    /// Le lien ouvre encore : le secrétariat peut le fermer.
    #[serde(default)]
    pub ouvert: bool,
}

/// Ce que voit l'établissement d'accueil avant de télécharger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionPubliqueDto {
    pub etablissement: String,
    pub eleve: String,
    pub titres: Vec<String>,
    pub expire_le: DateTime<Utc>,
}
