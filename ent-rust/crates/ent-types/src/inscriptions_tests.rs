//! INS-53 : sessions de tests d'admission. Les résultats sont des avis internes (contexte « pédagogique »), jamais une
//! décision ; les besoins annoncés sont rappelés sans détail médical.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTestBody {
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    #[serde(default)]
    pub surveillants: Option<String>,
    #[serde(default)]
    pub consignes: Option<String>,
    #[serde(default)]
    pub dossiers: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatTestDto {
    pub dossier_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub niveau: Option<String>,
    pub besoins: Vec<String>,
    pub convoque_le: Option<DateTime<Utc>>,
    /// `present`, `absent`, ou rien avant l'appel.
    pub presence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTestDto {
    pub id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub surveillants: Option<String>,
    pub consignes: Option<String>,
    pub candidats: Vec<CandidatTestDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatsTestBody {
    pub dossiers: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceTestBody {
    pub dossier_id: Uuid,
    #[serde(default)]
    pub presence: Option<String>,
}
