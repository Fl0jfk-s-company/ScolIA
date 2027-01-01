//! INS-54 : avis demandé à un tiers sans compte (club, conservatoire, section internationale) par un lien à usage unique.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Durée de validité du lien du tiers (R-I23).
pub const JOURS_LIEN_AVIS_EXTERNE: i64 = 7;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeAvisExterneBody {
    /// Nom de l'organisme (ce que la famille lit).
    pub organisme: String,
    pub email: String,
    /// Question posée au tiers, telle qu'il la lira.
    pub question: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisExterneDto {
    pub id: Uuid,
    pub organisme: String,
    pub email: String,
    pub question: String,
    pub expire_le: DateTime<Utc>,
    pub repondu_le: Option<DateTime<Utc>>,
    /// `favorable`, `reserve`, `defavorable` ou `sans_avis`, après réponse.
    pub sens: Option<String>,
    pub texte: Option<String>,
}

/// Le strict nécessaire montré au tiers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisExternePublicDto {
    pub etablissement: String,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub niveau_vise: Option<String>,
    pub question: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JetonAvisExterneBody {
    pub id: Uuid,
    pub jeton: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseAvisExterneBody {
    pub id: Uuid,
    pub jeton: String,
    pub sens: String,
    pub texte: String,
}
