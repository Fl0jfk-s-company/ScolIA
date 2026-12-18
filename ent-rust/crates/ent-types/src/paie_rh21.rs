//! Types JSON du socle 49 (paie), lot RH21 : veille annuelle (campagne de fin d'année, notes de version).
//!
//! Aucune valeur réglementaire ici : le référentiel est celui de RH11. Le serveur décide (droits, preuve, double regard).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une étape de la campagne de fin d'année.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EtapeCampagneDto {
    /// `parametres_nationaux`, `norme_dsn`, `avenants_epnl`, `jeu_reference`, `notes_version` ou `revue_externe`.
    pub code: String,
    /// Date limite (décembre de l'année précédente).
    pub echeance: NaiveDate,
    pub faite_le: Option<NaiveDate>,
    /// `faite`, `depassee`, `proche` ou `lointaine`.
    pub niveau: String,
}

/// La campagne qui prépare le 1er janvier de `annee`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CampagneDto {
    pub annee: i32,
    pub etapes: Vec<EtapeCampagneDto>,
    /// Codes de paramètres nationaux sans valeur validée au 1er janvier de `annee`.
    pub parametres_manquants: Vec<String>,
    /// Vrai dès le 1er décembre si des paramètres manquent encore (RK-RH3).
    pub alerte_parametres: bool,
}

/// Corps de `POST /paie/campagne/{annee}/etapes/{code}/faite` : la preuve est obligatoire.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EtapeFaiteBody {
    pub preuve_note: String,
}

/// Corps de `POST /paie/notes-version` (RHP-300).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedigerNoteBody {
    pub annee: i32,
    pub titre: String,
    pub contenu: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteVersionDto {
    pub id: Uuid,
    pub annee: i32,
    pub titre: String,
    pub contenu: String,
    pub redige_le: DateTime<Utc>,
    /// Absente tant que la note n'est pas signée par une autre personne que son rédacteur.
    pub signe_le: Option<DateTime<Utc>>,
}
