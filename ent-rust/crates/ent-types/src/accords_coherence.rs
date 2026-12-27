//! Types JSON du socle 18, lot FO5 : usages déclarés des accords et incohérences (`/accords/coherence`, `/accords/usages`,
//! `/accords/mes/usages`). Aucune règle ici : le serveur décide (droit `autorisations.gerer`, verdicts).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageDeclareDto {
    pub id: Uuid,
    pub eleve: String,
    pub objet: String,
    pub usage: String,
    pub contexte_type: String,
    pub intitule: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IncoherenceDto {
    pub id: Uuid,
    pub eleve: String,
    pub objet: String,
    pub usage: String,
    pub intitule: String,
    pub verdict: String,
    pub detecte_le: DateTime<Utc>,
    /// L'incohérence peut être justifiée (sinon, seul le retrait de l'usage est proposé).
    pub justifiable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoherenceObjetDto {
    pub libelle: String,
    pub usages_en_cours: i64,
    pub ouvertes: i64,
    pub traitees: i64,
    pub delai_moyen_heures: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsageChoixDto {
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetChoixDto {
    pub code: String,
    pub libelle: String,
    pub usages: Vec<UsageChoixDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CoherenceDto {
    pub ouvertes: Vec<IncoherenceDto>,
    pub usages: Vec<UsageDeclareDto>,
    pub total_usages: i64,
    pub par_objet: Vec<CoherenceObjetDto>,
    /// Accords d'élève actifs et leurs usages, pour le formulaire de déclaration.
    pub objets: Vec<ObjetChoixDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BilanControle {
    pub examines: i64,
    pub nouvelles: i64,
    pub regularisees: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeclarerUsagesBody {
    pub objet_code: String,
    pub usage_code: String,
    pub contexte_type: String,
    pub intitule: String,
    pub classe_id: Uuid,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveEcarte {
    pub eleve: String,
    pub verdict: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BilanDeclaration {
    pub declares: i64,
    /// Élèves pour qui l'usage n'est pas permis : il n'est pas enregistré, et ne doit pas avoir lieu.
    pub ecartes: Vec<EleveEcarte>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TraiterIncoherenceBody {
    /// `retirer` (l'usage cesse) ou `justifier`.
    pub issue: String,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonUsageDto {
    pub prenom: String,
    pub objet: String,
    pub usage: String,
    pub intitule: String,
    pub depuis: NaiveDate,
}
