//! CDI-161, CDI-162 : demandes de prêt faites depuis le téléphone et validées au comptoir.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réglage S-4507 : les élèves peuvent-ils demander un prêt depuis leur téléphone ? Non par défaut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagePretMobileDto {
    pub pret_mobile: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderPretDto {
    /// Code-barres lu sur le document pris en rayon.
    pub code_barres: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandePretDto {
    pub id: Uuid,
    pub titre: String,
    pub code_barres: String,
    pub demandee_le: DateTime<Utc>,
    /// « en_attente », « validee », « refusee » ou « expiree ».
    pub etat: String,
    #[serde(default)]
    pub motif_refus: Option<String>,
    /// Nom de la personne : rempli pour le comptoir seulement.
    #[serde(default)]
    pub emprunteur: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefuserDemandeDto {
    pub motif: String,
}
