//! Procédure « élève introuvable » (socle 14), routes `/accueil/recherches`. Les alertes sont **simulées** : rien n'est
//! envoyé.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechercheOuvertureDto {
    pub eleve_id: Uuid,
    /// `appel`, `portail` ou `autre`.
    pub origine: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeSaisieDto {
    pub code: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClotureRechercheDto {
    pub issue: String,
    pub compte_rendu: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechercheDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_label: String,
    pub origine: String,
    pub signale_le: DateTime<Utc>,
    #[serde(default)]
    pub cloture_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub issue: Option<String>,
    #[serde(default)]
    pub compte_rendu: Option<String>,
}

/// Une trace du jour situant l'élève, de la plus récente à la plus ancienne. Jamais de motif de santé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LieuConnuDto {
    /// `emploi_du_temps`, `appel`, `infirmerie`, `sortie`, `remise`.
    pub source: String,
    /// Heure de l'établissement `HH:MM` (vide si la source n'en a pas).
    pub heure: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactRechercheDto {
    pub nom: String,
    pub relation: String,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub telephone_2: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub code: String,
    pub note: String,
    pub fait_le: DateTime<Utc>,
}

/// Ligne de la liste de contrôle : faite quand au moins une étape de ce code est enregistrée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDto {
    pub code: String,
    pub faite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechercheDetailDto {
    pub recherche: RechercheDto,
    pub lieux: Vec<LieuConnuDto>,
    pub contacts: Vec<ContactRechercheDto>,
    pub controle: Vec<ControleDto>,
    pub etapes: Vec<EtapeDto>,
}
