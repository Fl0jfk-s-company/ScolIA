//! Types JSON des routes `/documents/courrier*` du socle 7 (lots D10 et D12) : le registre du courrier.
//!
//! Aucune règle ici : le serveur décide (droits, sensibilité, visibilité des courriers C3, ordre des suites). Le
//! registre ne porte jamais le contenu d'un courrier : correspondant et objet en quelques mots, le scan est un document.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Suite donnée à un courrier arrivé. Ordre : à traiter, traité, classé ; jamais de retour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuiteCourrier {
    ATraiter,
    Traite,
    Classe,
}

impl SuiteCourrier {
    pub fn code(self) -> &'static str {
        match self {
            Self::ATraiter => "a_traiter",
            Self::Traite => "traite",
            Self::Classe => "classe",
        }
    }
}

/// Mode d'envoi d'un courrier parti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeEnvoi {
    Lettre,
    RecommandeAr,
    Remise,
    Electronique,
}

impl ModeEnvoi {
    pub fn code(self) -> &'static str {
        match self {
            Self::Lettre => "lettre",
            Self::RecommandeAr => "recommande_ar",
            Self::Remise => "remise",
            Self::Electronique => "electronique",
        }
    }
}

/// Courrier arrivé à enregistrer (DCT-115). `date` : jour de réception (par défaut aujourd'hui, jamais futur).
/// `sensibilite` : `C1`, `C2` ou `C3` (un C3 exige une affectation à la direction).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieArrivee {
    #[serde(default)]
    pub date: Option<NaiveDate>,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    #[serde(default)]
    pub document_id: Option<Uuid>,
    #[serde(default)]
    pub affecte_a: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

/// Courrier parti à enregistrer (DCT-117, DCT-118). Un recommandé avec accusé porte son numéro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieDepart {
    #[serde(default)]
    pub date: Option<NaiveDate>,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    #[serde(default)]
    pub document_id: Option<Uuid>,
    pub mode: ModeEnvoi,
    #[serde(default)]
    pub recommande_numero: Option<String>,
}

/// Filtre de recherche du registre (paramètres de requête, tous facultatifs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FiltreCourrier {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sens: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub du: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
    /// Recherche libre dans le numéro, le correspondant et l'objet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
}

/// Affectation d'un courrier arrivé : une personne du personnel et/ou un service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AffectationCourrierBody {
    #[serde(default)]
    pub user_id: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

/// Une ligne du registre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourrierDto {
    pub id: Uuid,
    /// `arrivee` ou `depart`.
    pub sens: String,
    /// Numéro affiché, ex. `A-2026-0001`.
    pub numero: String,
    pub date_courrier: NaiveDate,
    pub correspondant: String,
    pub objet: String,
    /// `C1`, `C2` ou `C3`.
    pub sensibilite: String,
    pub document_id: Option<Uuid>,
    pub affecte_a_user_id: Option<Uuid>,
    pub service: Option<String>,
    /// `a_traiter`, `traite` ou `classe`.
    pub suite: String,
    pub traite_le: Option<DateTime<Utc>>,
    /// Départ seulement : `lettre`, `recommande_ar`, `remise` ou `electronique`.
    pub envoi_mode: Option<String>,
    pub recommande_numero: Option<String>,
    pub ar_document_id: Option<Uuid>,
    pub ar_recu_le: Option<NaiveDate>,
}
