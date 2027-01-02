//! Socle 45 (CDI) : règlement et liens utiles, bilan de l'année, contrôle de conservation, appel d'un adulte.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RessourceCdiDto {
    pub id: Uuid,
    pub titre: String,
    pub adresse: String,
    #[serde(default)]
    pub rubrique: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleRessourceCdiDto {
    pub titre: String,
    pub adresse: String,
    #[serde(default)]
    pub rubrique: String,
}

/// Ce que tout le monde lit : le règlement et les liens.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfosCdiDto {
    pub reglement: String,
    pub ressources: Vec<RessourceCdiDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementCdiDto {
    pub texte: String,
}

/// CDI-245, CDI-204 : des nombres seuls, depuis la rentrée. Aucun nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanAnnuelCdiDto {
    pub depuis: NaiveDate,
    pub prets: i64,
    /// Même période de l'année précédente.
    #[serde(default)]
    pub prets_n1: i64,
    #[serde(default)]
    pub passages_n1: i64,
    pub prets_par_nature: Vec<(String, i64)>,
    pub reservations: i64,
    pub notices_ajoutees: i64,
    pub exemplaires_entres: i64,
    pub exemplaires_retires: i64,
    pub pertes: i64,
    pub passages: i64,
    /// Absent sous cinq élèves : un si petit nombre désigne des personnes.
    #[serde(default)]
    pub eleves_accueillis: Option<i64>,
}

/// CDI-268 : ce que le délégué à la protection des données vérifie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleConservationCdiDto {
    pub delai_jours: i32,
    pub prets_delies: i64,
    /// Devrait rester à zéro : le passage quotidien délie les prêts rendus au-delà du délai.
    pub en_retard_de_deliement: i64,
}
