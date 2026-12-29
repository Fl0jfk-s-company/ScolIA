//! Plan de classe (N5) : contrat JSON des routes `/cahier/plan-classe/*`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Plus grand nombre de rangs ou de places par rang.
pub const PLAN_DIMENSION_MAX: i16 = 12;

/// Une place occupée. `rang` 1 est le premier rang, côté tableau ; `colonne` 1 est à gauche vu du professeur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacePlanDto {
    pub rang: i16,
    pub colonne: i16,
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElevePlanDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
}

/// Le plan d'un cours, avec ses élèves du jour. `version` vaut 0 tant que rien n'a été enregistré.
/// Les élèves sans place sont ceux de `eleves` qui n'apparaissent pas dans `places`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanClasseDto {
    pub cours_id: Uuid,
    pub libelle: String,
    /// Code de la classe ou du groupe du cours.
    pub cible: String,
    pub rangees: i16,
    pub colonnes: i16,
    pub version: i32,
    pub places: Vec<PlacePlanDto>,
    pub eleves: Vec<ElevePlanDto>,
    pub modifiable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanClasseBody {
    pub rangees: i16,
    pub colonnes: i16,
    /// Version lue : un plan modifié entre-temps par quelqu'un d'autre n'est pas écrasé.
    pub version: i32,
    pub places: Vec<PlacePlanDto>,
}
