//! Reprise de l'ancien module de stages (socle 39, §26) : export lu tel quel (les champs inconnus, jetons et
//! codes compris, sont ignorés), élèves rapprochés à la main.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AncienEleve {
    pub first_name: String,
    pub last_name: String,
    pub class_name: String,
    pub date_naissance: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AncienneEntreprise {
    pub name: String,
    pub address: String,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub siret: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AncienHoraire {
    pub period_start: String,
    pub period_end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AncienneConvention {
    pub id: String,
    pub status: String,
    pub internship_kind: String,
    pub student: AncienEleve,
    pub company: AncienneEntreprise,
    pub schedule: AncienHoraire,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AncienneOffre {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub company_name: String,
    pub description: String,
    pub positions_count: i64,
    pub period_start: Option<String>,
    pub period_end: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportAncienStages {
    pub conventions: Vec<AncienneConvention>,
    pub offers: Vec<AncienneOffre>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidatRapprochementDto {
    pub eleve_id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LigneRepriseDto {
    pub source_id: String,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub candidats: Vec<CandidatRapprochementDto>,
    pub deja_repris: bool,
    pub probleme: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyseRepriseDto {
    pub conventions: Vec<LigneRepriseDto>,
    pub offres: u32,
    pub offres_deja_reprises: u32,
    /// Stages déclarés de la première version, pas encore devenus des dossiers.
    pub declares_a_reprendre: u32,
}

/// Élève choisi à la main pour une convention de l'export.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChoixEleveBody {
    pub source_id: String,
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppliquerRepriseBody {
    pub export: ExportAncienStages,
    pub choix: Vec<ChoixEleveBody>,
    /// Reprendre les stages déclarés avec ce dispositif ; absent : ne pas les reprendre.
    pub dispositif_declares: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BilanRepriseDto {
    pub dossiers: u32,
    pub organismes: u32,
    pub offres: u32,
    pub ecartes: Vec<String>,
    /// Conventions déjà signées et encore à venir : à enregistrer comme signées hors ENT depuis le dossier.
    pub signees_a_enregistrer: u32,
}
