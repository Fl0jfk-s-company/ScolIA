//! Socle 44, lot RM8 : prévision et préparation de rentrée. Formes des échanges `/materiel/rentree*`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeReglageDto {
    /// Marge de réserve appliquée aux quantités par élève ou par classe.
    pub marge_pct: i32,
    /// Rappel d'une tâche avant son échéance.
    pub rappel_jours: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeAnneeDto {
    pub id: Uuid,
    pub libelle: String,
    pub date_debut: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreePersonneDto {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeBesoinSaisieDto {
    pub annee_id: Uuid,
    pub libelle: String,
    pub categorie: String,
    #[serde(default)]
    pub niveau: Option<String>,
    /// `eleve`, `classe` ou `fixe`.
    pub base: String,
    pub quantite: i32,
    #[serde(default)]
    pub effectif_prevu: Option<i32>,
    #[serde(default)]
    pub stock_saisi: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeBesoinModifDto {
    pub version: i32,
    pub quantite: i32,
    #[serde(default)]
    pub effectif_prevu: Option<i32>,
    #[serde(default)]
    pub stock_saisi: Option<i32>,
    /// Faux : le besoin est retiré (jamais supprimé).
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeBesoinDto {
    pub id: Uuid,
    pub libelle: String,
    pub categorie: String,
    pub niveau: Option<String>,
    pub base: String,
    pub quantite: i32,
    pub effectif_prevu: Option<i32>,
    pub stock_saisi: Option<i32>,
    pub version: i32,
    /// Élèves ou classes retenus (0 pour une quantité fixe).
    pub effectif: i32,
    /// `saisi`, `annee`, `annee_courante`, `sans` (aucune donnée) ou `fixe`.
    pub effectif_source: String,
    pub total: i32,
    pub stock: i32,
    pub a_commander: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeTacheDto {
    pub id: Uuid,
    pub libelle: String,
    pub echeance: NaiveDate,
    pub responsable_user_id: Option<Uuid>,
    pub responsable_nom: Option<String>,
    pub fait_le: Option<DateTime<Utc>>,
    /// `faite`, `retard`, `proche` ou `a_venir`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeTacheSaisieDto {
    pub annee_id: Uuid,
    pub libelle: String,
    pub echeance: NaiveDate,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreePreparerDto {
    pub annee_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeFaitDto {
    pub fait: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RentreeTableauDto {
    pub annee_id: Option<Uuid>,
    pub annees: Vec<RentreeAnneeDto>,
    pub niveaux: Vec<String>,
    pub personnes: Vec<RentreePersonneDto>,
    pub reglage: RentreeReglageDto,
    pub besoins: Vec<RentreeBesoinDto>,
    pub taches: Vec<RentreeTacheDto>,
}
