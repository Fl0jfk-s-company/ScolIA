//! Remplacements de surveillants : une demande par jour, des créneaux, des réponses et un choix.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreneauSaisi {
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleDemandeRemplacement {
    pub jour: NaiveDate,
    /// Qui est remplacé (texte court, sans motif).
    pub remplace: String,
    pub mission: String,
    #[serde(default)]
    pub lieu: Option<String>,
    pub limite: DateTime<Utc>,
    pub creneaux: Vec<CreneauSaisi>,
    /// Comptes à prévenir.
    pub destinataires: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseCreneauDto {
    pub user_id: Uuid,
    pub nom: String,
    pub disponible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreneauRemplacementDto {
    pub id: Uuid,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub retenu: Option<String>,
    /// Vu par la gestion : toutes les réponses. Vu par la personne invitée : la sienne seulement.
    pub reponses: Vec<ReponseCreneauDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeRemplacementDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub remplace: String,
    pub mission: String,
    pub lieu: Option<String>,
    pub limite: DateTime<Utc>,
    /// `ouverte`, `close` ou `annulee`.
    pub etat: String,
    pub invites: i64,
    /// Le compte qui lit a été prévenu : lui seul peut répondre.
    #[serde(default)]
    pub invite: bool,
    pub creneaux: Vec<CreneauRemplacementDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponsesRemplacementBody {
    /// (créneau, disponible)
    pub reponses: Vec<(Uuid, bool)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoisirRemplacantBody {
    pub creneau_id: Uuid,
    /// `None` : revenir sur le choix.
    pub user_id: Option<Uuid>,
}

/// Combien d'années scolaires une demande est gardée après celle du jour demandé (réglable, 1 par défaut).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationRsvDto {
    pub annees_apres: i16,
}
