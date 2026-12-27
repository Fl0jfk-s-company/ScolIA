//! Anniversaires du personnel et des élèves. **Aucune date de naissance, aucun âge** ne circule : des noms, rangés
//! par jour où on les fête.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeteEleveDto {
    pub prenom: String,
    pub nom: String,
    pub classe: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetePersonnelDto {
    pub prenom: String,
    pub nom: String,
    #[serde(default)]
    pub fonction: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetesJourDto {
    pub date: NaiveDate,
    #[serde(default)]
    pub eleves: Vec<FeteEleveDto>,
    #[serde(default)]
    pub personnels: Vec<FetePersonnelDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnniversairesDto {
    pub jours: Vec<FetesJourDto>,
}

/// Mon anniversaire tel que je l'ai donné (ou que le secrétariat l'a saisi).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonAnniversaireDto {
    #[serde(default)]
    pub jour: Option<u32>,
    #[serde(default)]
    pub mois: Option<u32>,
    pub masque: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourMoisBody {
    pub jour: u32,
    pub mois: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetraitAnniversaireDto {
    pub retire: bool,
}

/// Tableau collé « Nom ; Prénom ; JJ/MM ». Sans `confirmer`, aperçu seul : rien n'est écrit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAnniversairesBody {
    pub contenu: String,
    #[serde(default)]
    pub confirmer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImportAnniversaireDto {
    pub agent_id: Uuid,
    pub nom: String,
    pub jour: u32,
    pub mois: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAnniversairesResultat {
    pub reconnus: Vec<LigneImportAnniversaireDto>,
    /// Lignes laissées de côté, avec leur numéro et la raison (inconnu, ambigu, date illisible).
    pub refusees: Vec<String>,
    pub enregistre: bool,
}
