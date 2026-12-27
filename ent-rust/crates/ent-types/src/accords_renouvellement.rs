//! Types JSON du socle 18, lot FO8 : renouvellement de rentrée (`/accords/renouvellement`, `/accords/campagne`,
//! `/accords/revue`). Aucune règle ici : le serveur décide (qualité du décideur, usages repris, version relue, droits
//! `autorisations.gerer`). Ces types reflètent le JSON de `ent-api/src/accords_s18.rs`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CampagneRenouvellement {
    pub id: Uuid,
    pub annee_scolaire: i16,
    pub message: Option<String>,
    pub ouverte_le: DateTime<Utc>,
    pub cloturee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UsageRenouvellement {
    pub code: String,
    pub libelle: String,
    /// `valide`, `a_reprendre`, `nouveau` ou `refuse`.
    pub statut: String,
    pub ma_decision: Option<bool>,
    pub decide_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccordRenouvellement {
    pub objet_code: String,
    pub libelle: String,
    pub nature: String,
    pub version_courante: i32,
    pub version_precedente: Option<i32>,
    pub texte_precedent: Option<String>,
    pub texte: String,
    pub texte_provisoire: bool,
    pub usages: Vec<UsageRenouvellement>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SujetRenouvellement {
    pub eleve_id: Option<Uuid>,
    pub prenom: String,
    pub accords: Vec<AccordRenouvellement>,
}

/// `GET /accords/renouvellement`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PlanRenouvellementDto {
    pub campagne: Option<CampagneRenouvellement>,
    pub sujets: Vec<SujetRenouvellement>,
}

/// `POST /accords/renouvellement/reprendre`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReprendreBody {
    pub objet_code: String,
    pub eleve_id: Option<Uuid>,
    /// Numéro de version du texte que la famille vient de lire.
    pub version_vue: i32,
    pub usages: Vec<String>,
}

/// Réponse de `POST /accords/renouvellement/reprendre`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionReprise {
    pub decision: String,
    pub qualite: String,
    pub version: i32,
}

/// `POST /accords/campagne`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OuvrirCampagneBody {
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviObjetRenouvellement {
    pub objet_code: String,
    pub libelle: String,
    pub a_reprendre: i64,
    pub renouveles: i64,
}

/// `GET /accords/campagne` (réponse `null` : aucune campagne encore ouverte).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviCampagneDto {
    pub campagne: CampagneRenouvellement,
    pub objets: Vec<SuiviObjetRenouvellement>,
    pub total_a_reprendre: i64,
    pub total_renouveles: i64,
    /// Comptes qu'une relance préviendrait aujourd'hui.
    #[serde(default)]
    pub a_relancer: i64,
    /// Jour de la dernière relance envoyée.
    #[serde(default)]
    pub derniere_relance: Option<chrono::NaiveDate>,
}

/// `GET /accords/revue`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RevueObjetDto {
    pub objet_code: String,
    pub libelle: String,
    pub nature: String,
    pub validite: String,
    pub version: Option<i32>,
    pub publiee_le: Option<DateTime<Utc>>,
    pub nb_usages: i64,
    pub raisons: Vec<String>,
}
