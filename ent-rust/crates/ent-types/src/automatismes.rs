//! Socle 31 (lot AU2) : registre des automatismes et leurs réglages
//! (`docs/socles/31_AUTOMATISATIONS.md` §8). Routes `ent-api/src/automatismes.rs`. Aucune logique métier.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Un paramètre réglable, avec ses bornes et sa valeur courante (ou le défaut).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamAutomatismeDto {
    pub code: String,
    pub libelle: String,
    /// `entier`, `duree_minutes`, `booleen`.
    pub type_valeur: String,
    pub min: i32,
    pub max: i32,
    pub defaut: i32,
    /// Valeur en vigueur : l'entier, ou 0/1 pour un booléen.
    pub valeur: i32,
}

/// Une ligne de la page « Ce que ScolIA fait automatiquement ici ».
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutomatismeDto {
    pub code: String,
    pub socle: i16,
    pub libelle: String,
    pub description: String,
    /// Touche l'extérieur (familles, élèves, tiers).
    pub externe: bool,
    /// `obligatoire`, `reglable`, `desactivable`.
    pub mode: String,
    pub actif: bool,
    pub params: Vec<ParamAutomatismeDto>,
    /// Dernier passage de la tâche de fond liée, s'il y en a une.
    pub dernier_passage: Option<DateTime<Utc>>,
    /// Résultat du dernier passage (`succes`, `echec`, `saute_verrou`…).
    pub dernier_resultat: Option<String>,
    /// Passages en échec sur 30 jours.
    pub echecs_30j: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ValeurParamBody {
    pub code: String,
    pub valeur: i32,
}

/// `POST /automatismes/{code}/reglage` : `actif` absent = inchangé.
#[derive(Clone, Debug, Deserialize)]
pub struct ReglerAutomatismeBody {
    #[serde(default)]
    pub actif: Option<bool>,
    #[serde(default)]
    pub params: Vec<ValeurParamBody>,
}
