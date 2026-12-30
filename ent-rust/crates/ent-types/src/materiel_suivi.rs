//! Socle 44 : traitement des demandes d'intervention (RSM-167 à 179) et fiche des biens (RSM-103, 106, 114, 116).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une demande ouverte vue par qui la traite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementDto {
    pub id: Uuid,
    pub ou: String,
    pub description: String,
    pub urgence: String,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    /// Délai dépassé : 2 jours (haute), 10 (normale), 30 (basse).
    pub en_retard: bool,
    #[serde(default)]
    pub affecte_user_id: Option<Uuid>,
    #[serde(default)]
    pub affecte_nom: Option<String>,
    #[serde(default)]
    pub attente_motif: Option<String>,
    #[serde(default)]
    pub temps_minutes: Option<i32>,
    #[serde(default)]
    pub cout_centimes: Option<i64>,
    #[serde(default)]
    pub transmise_a: Option<String>,
    #[serde(default)]
    pub transmise_le: Option<NaiveDate>,
}

/// Saisie du traitement : la ligne entière (un champ vide efface).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementSaisieDto {
    pub affecte_user_id: Option<Uuid>,
    #[serde(default)]
    pub attente_motif: String,
    pub temps_minutes: Option<i32>,
    pub cout_centimes: Option<i64>,
    #[serde(default)]
    pub transmise_a: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicheBienDto {
    pub salle_id: Option<Uuid>,
    pub garantie_fin: Option<NaiveDate>,
    pub valeur_centimes: Option<i64>,
}

/// Un bien avec sa salle, sa garantie et sa valeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BienFicheDto {
    pub id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub etat: String,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub salle: Option<String>,
    #[serde(default)]
    pub acquis_le: Option<NaiveDate>,
    #[serde(default)]
    pub garantie_fin: Option<NaiveDate>,
    #[serde(default)]
    pub valeur_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalleMaterielDto {
    pub id: Uuid,
    pub libelle: String,
}
