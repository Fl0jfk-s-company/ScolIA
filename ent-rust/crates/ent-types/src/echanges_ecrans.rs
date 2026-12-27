//! Socle 9 : ce que les écrans d'imports et d'exports affichent (lots X2c, X7).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un lot d'import déjà déposé (sans ses lignes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotImportResumeDto {
    pub id: Uuid,
    pub format: String,
    pub nom_fichier: String,
    /// `previsualise`, `applique` ou `annule`.
    pub statut: String,
    pub cree_le: DateTime<Utc>,
    pub nb_lignes: i64,
    pub nb_creees: i64,
    pub nb_rejets: i64,
}

/// Un élève à qui il manque une donnée attendue par les applications nationales.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveIncompletDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub manques: Vec<String>,
}

/// Contrôle fait avant de produire un export : rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreControleExportDto {
    pub nb_eleves: i64,
    pub sans_ine: i64,
    pub sans_date_naissance: i64,
    pub sans_sexe: i64,
    /// Les premiers élèves à corriger (50 au plus).
    pub incomplets: Vec<EleveIncompletDto>,
    pub classes: Vec<String>,
}

/// Une ligne du registre des exports produits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportTraceDto {
    pub type_export: String,
    pub perimetre: String,
    pub nb_personnes: Option<i32>,
    pub par: Option<String>,
    pub le: DateTime<Utc>,
}
