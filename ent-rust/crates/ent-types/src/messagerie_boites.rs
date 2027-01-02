//! Boîtes de service de la messagerie (socle 16, lot M3) : contrats des routes `/messagerie/boites*`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoiteServiceDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub sensibilite: String,
    pub actif: bool,
    pub delai_vise_jours: i16,
    pub message_accueil: Option<String>,
    pub reponse_auto: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreBoiteDto {
    pub personne_id: Uuid,
    pub nom_affiche: String,
    /// `designation`, `mission`…
    pub source: String,
}

/// Une conversation dans la file d'une boîte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneFileBoiteDto {
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub sujet: String,
    pub origine: String,
    /// `nouveau`, `pris`, `attente_famille`, `traite`, `transfere`.
    pub statut: String,
    pub pris_par: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub urgence: bool,
    pub dernier_message_le: DateTime<Utc>,
    pub etiquettes: String,
}

/// Note réservée aux membres de la boîte, jamais lue par la famille.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteBoiteDto {
    pub id: Uuid,
    pub auteur: String,
    pub corps: String,
    pub transfert: bool,
    pub cree_le: DateTime<Utc>,
}

/// Un professeur à qui une famille peut écrire à propos de son enfant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfesseurJoignableDto {
    pub user_id: Uuid,
    pub nom: String,
    pub matieres: Option<String>,
    pub professeur_principal: bool,
}
