//! Contraintes et diagnostic d'emploi du temps (socle 10, lots T6 et T7). Mêmes noms de champs
//! que `ent-db`.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContrainteEdtDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub site2_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_id: Option<Uuid>,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub valeur: Option<i16>,
    #[serde(default)]
    pub valable_du: Option<NaiveDate>,
    #[serde(default)]
    pub valable_au: Option<NaiveDate>,
    pub libelle: String,
    /// `dure` | `souple`.
    pub force: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleContrainteEdtBody {
    pub annee_id: Uuid,
    pub nature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site2_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classe_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lieu_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jour_semaine: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valeur: Option<i16>,
    pub libelle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjetDiagnosticDto {
    /// `cours`, `intervenant`, `classe`, `lieu`, `type_lieu`, `piece`, `placement`.
    pub genre: String,
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemeDiagnosticDto {
    pub code: String,
    pub gravite: String,
    pub objets: Vec<ObjetDiagnosticDto>,
    #[serde(default)]
    pub demande: Option<i64>,
    #[serde(default)]
    pub capacite: Option<i64>,
    /// `structure`, `service`, `indisponibilite`, `lieu`, `verrou`, `grille`.
    pub correction: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticEdtDto {
    pub version_id: Uuid,
    pub bloquants: Vec<ProblemeDiagnosticDto>,
    pub avertissements: Vec<ProblemeDiagnosticDto>,
    pub faisable: bool,
}
