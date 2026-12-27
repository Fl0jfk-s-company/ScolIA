//! Invitations à un événement de l'agenda (socle 17, AN4). Le contrat `MonInvitationDto` est lu par les mobiles.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `GET /invitations/miennes` et `POST /invitations/{id}/reponse`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MonInvitationDto {
    pub id: Uuid,
    pub evenement_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub lieu: Option<String>,
    pub message: String,
    /// `invite`, `vient`, `ne_vient_pas` ou `attente`.
    pub etat: String,
    pub accompagnants: i16,
    pub accompagnants_max: i16,
    pub repondre_avant: Option<DateTime<Utc>>,
    pub close: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReponseInvitationBody {
    pub vient: bool,
    #[serde(default)]
    pub accompagnants: i16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReglageInvitationBody {
    #[serde(default)]
    pub places: Option<i32>,
    #[serde(default)]
    pub accompagnants_max: i16,
    #[serde(default)]
    pub reponse_avant: Option<DateTime<Utc>>,
    #[serde(default)]
    pub message: String,
}

/// Un événement publié à venir, vu par l'équipe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvenementInvitableDto {
    pub evenement_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    /// Absent : pas encore d'invitation ; sinon `brouillon`, `ouverte` ou `close`.
    pub etat: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LigneInviteDto {
    pub id: Uuid,
    pub nom: String,
    pub externe: bool,
    pub etat: String,
    pub accompagnants: i16,
    pub presents: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableauInvitationDto {
    pub evenement_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    /// `aucune`, `brouillon`, `ouverte` ou `close`.
    pub etat: String,
    pub reglage: ReglageInvitationBody,
    pub invites: Vec<LigneInviteDto>,
    pub sans_reponse: i64,
    pub refus: i64,
    pub en_attente: i64,
    /// Personnes attendues (invités venant et accompagnants).
    pub places_prises: i64,
    pub presents: i64,
    /// Lignes non affichées (élèves protégés).
    pub masques: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportInvitesBody {
    /// Une personne par ligne : `Nom` ou `Nom ; courriel`.
    pub texte: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportInvitesDto {
    pub ajoutes: i64,
    pub doublons: i64,
    pub rejetes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenceInviteBody {
    /// Personnes entrées ; `null` annule le pointage.
    pub presents: Option<i16>,
}
