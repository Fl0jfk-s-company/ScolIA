//! Socle 11, lot MB7 : baux hors ligne, ordres de purge à distance, parc des téléphones et réglages (`11_MOBILE.md` §12,
//! `11_MB7_LIVRAISON.md`). Une date de fin, un inventaire et un effacement : le serveur sait ce qui est sorti et jusqu'à quand.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Demande d'un bail avant de garder une donnée sur le téléphone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BailSaisieDto {
    pub profil: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objet_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objet_id: Option<Uuid>,
    /// Nombre de personnes concernées par les données gardées (pour l'inventaire d'un appareil perdu).
    #[serde(default)]
    pub nb_personnes: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BailDto {
    pub id: Uuid,
    pub profil: String,
    pub libelle: String,
    pub sensibilite: String,
    pub nb_personnes: i32,
    pub emis_le: DateTime<Utc>,
    pub expire_le: DateTime<Utc>,
    /// `actif`, `rendu`, `expire`, `purge_demandee`, `purge_confirmee`.
    pub etat: String,
}

/// Ordre d'effacement à exécuter par ce téléphone.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrdrePurgeDto {
    pub id: Uuid,
    pub motif: String,
    pub ordonne_le: DateTime<Utc>,
}

/// Ce qu'un appareil perdu emportait, à la déclaration de la perte.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventairePerteDto {
    pub appareil_id: Uuid,
    pub baux: Vec<BailDto>,
    pub nb_personnes: i32,
    /// Plus haute sensibilité gardée (`C0` à `C3`), vide si rien.
    pub sensibilite_max: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppareilParcDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub personne: String,
    pub nom: String,
    pub plateforme: String,
    pub cree_le: DateTime<Utc>,
    pub derniere_vue_le: DateTime<Utc>,
    pub revoque_le: Option<DateTime<Utc>>,
    pub revoque_motif: Option<String>,
    pub baux_actifs: i64,
    /// Un effacement a été demandé et n'est pas confirmé par le téléphone.
    pub purge_en_attente: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfilHorsLigneDto {
    pub profil: String,
    pub libelle: String,
    pub sensibilite: String,
    /// Plafond fixé par ScolIA, en minutes ; l'établissement ne peut que le raccourcir.
    pub plafond_min: i32,
    pub duree_max_min: Option<i32>,
    pub desactive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfilReglageSaisieDto {
    pub profil: String,
    #[serde(default)]
    pub duree_max_min: Option<i32>,
    #[serde(default)]
    pub desactive: bool,
}
