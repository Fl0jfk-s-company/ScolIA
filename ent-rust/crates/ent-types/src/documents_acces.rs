//! Types JSON de l'accès temporaire et du dossier de contrôle (socle 7, lot D16). Aucune règle ici.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeAccesDto {
    /// `instance`, `controle`, `famille_consultation` ou `contentieux`.
    pub motif: String,
    pub libelle: String,
    /// Adresses des comptes qui pourront consulter.
    pub emails: Vec<String>,
    pub documents: Vec<Uuid>,
    pub jusqu_au: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentAccesDto {
    pub document_id: Uuid,
    pub titre: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccesTemporaireDto {
    pub id: Uuid,
    pub motif: String,
    pub libelle: String,
    pub jusqu_au: DateTime<Utc>,
    pub clos: bool,
    #[serde(default)]
    pub documents: Vec<DocumentAccesDto>,
    pub nb_beneficiaires: i64,
    pub nb_consultations: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierControleDto {
    pub libelle: String,
    pub documents: Vec<Uuid>,
}
