//! Mobilité internationale d'un stage (socle 39, lot ST9, `39_STAGES.md` §13.6, STG-311) : organisme étranger,
//! pièces exigées avant le départ, contacts d'urgence. Le serveur dit ce qui manque et si le départ est possible.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `etat` d'une pièce : `manquante`, `recue` (pas encore contrôlée), `verifiee`, `sans_objet` (Ariane seul, avec motif).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceMobiliteDto {
    pub code: String,
    pub exigee: bool,
    pub etat: String,
    /// Numéro de contrat ou d'inscription, référence du document classé. Interne.
    pub reference: Option<String>,
    pub valide_jusqu_au: Option<NaiveDate>,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactUrgenceDto {
    pub nom: String,
    pub lien: String,
    pub telephone: String,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobiliteDto {
    pub declaree: bool,
    pub pays: Option<String>,
    pub convention_langue: Option<String>,
    pub organisme_id: Option<Uuid>,
    pub organisme_pays: Option<String>,
    pub organisme_identifiant_type: Option<String>,
    pub organisme_identifiant: Option<String>,
    pub pieces: Vec<PieceMobiliteDto>,
    pub contacts: Vec<ContactUrgenceDto>,
    /// Codes des pièces exigées qui manquent (`contact_urgence` compris).
    pub manquants: Vec<String>,
    /// Vrai si la mobilité est déclarée et que rien d'exigé ne manque.
    pub depart_possible: bool,
    pub depart_le: Option<NaiveDate>,
    pub peut_agir: bool,
}

/// `PUT /stages/dossiers/{id}/mobilite`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarerMobiliteBody {
    /// Code ISO à deux lettres, différent de `FR`.
    pub pays: String,
    /// Seconde langue de la convention (code à deux lettres) : la version bilingue devient alors exigée.
    #[serde(default)]
    pub convention_langue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetirerMobiliteBody {
    pub motif: String,
}

/// `PUT /stages/dossiers/{id}/mobilite/pieces/{code}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceMobiliteBody {
    pub etat: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub valide_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub motif: Option<String>,
}

/// `PUT /stages/dossiers/{id}/mobilite/contacts` : remplace la liste.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactsUrgenceBody {
    pub contacts: Vec<ContactUrgenceDto>,
}

/// `PUT /stages/organismes/{id}/etranger` : un organisme sans SIRET, avec son identifiant national.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismeEtrangerBody {
    pub version: i32,
    pub pays: String,
    pub identifiant_type: String,
    pub identifiant: String,
}
