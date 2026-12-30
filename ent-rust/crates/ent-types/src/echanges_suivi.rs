//! Socle 9 : tableau de bord des échanges, décisions en bloc, comparaison de lots, élèves absents d'un fichier complet,
//! révocation des abonnements de calendrier d'une personne.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteEchangeDto {
    /// `alerte` ou `info`.
    pub niveau: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluxEchangeDto {
    pub nom: String,
    /// `entrant` ou `sortant`.
    pub sens: String,
    pub dernier: Option<DateTime<Utc>>,
    pub en_attente: i64,
    pub rejets: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauEchangesDto {
    pub seuil_volume_pct: i64,
    pub effectif_min: i64,
    pub alerte_attente_jours: i64,
    pub alertes: Vec<AlerteEchangeDto>,
    pub flux: Vec<FluxEchangeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeciderBlocBody {
    /// Champ concerné : `nom`, `prenom`, `date_naissance` ou `sexe`.
    pub champ: String,
    /// `source_modifiee`, `ecart_initial` ou `nouveau` : un conflit se tranche un par un.
    pub classe: String,
    pub reprendre: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlocDto {
    pub traites: i64,
    /// Élèves refusés et raison.
    pub refus: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChampModifieDto {
    pub personne: String,
    pub champ: String,
    pub avant: String,
    pub apres: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparaisonLotsDto {
    pub ancien: String,
    pub recent: String,
    pub ajoutes: Vec<String>,
    pub retires: Vec<String>,
    pub modifies: Vec<ChampModifieDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisparuDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: Option<String>,
    /// Décision déjà prise sur ce lot.
    pub decision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeciderDisparuBody {
    pub eleve_id: Uuid,
    /// `maintenu` ou `a_sortir`.
    pub decision: String,
    pub motif: String,
}

/// Une personne qui a des abonnements de calendrier en cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbonnesDto {
    pub user_id: Uuid,
    pub personne: String,
    pub agenda: i64,
    pub emploi_du_temps: i64,
}
