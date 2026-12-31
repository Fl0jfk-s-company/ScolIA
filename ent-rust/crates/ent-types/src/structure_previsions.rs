//! Socle 5 : combinaisons de choix (STR-99) et scénarios de structure prévisionnelle (STR-98).

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /structure/combinaisons` : lecture et simulation, rien n'est écrit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombinaisonsDemandeDto {
    pub annee_id: Uuid,
    /// Limite le tableau à une modalité (`specialite`, `langue_2`…) ; absent : tous les choix.
    #[serde(default)]
    pub modalite: Option<String>,
    /// Barrette essayée : ces offres sont placées au même moment, à la place de leurs barrettes.
    #[serde(default)]
    pub simulee: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombinaisonDto {
    pub enseignements: Vec<String>,
    pub effectif: i64,
    /// Les barrettes empêchent de suivre tous ces enseignements.
    pub bloquee: bool,
    /// Élèves nommés seulement quand la combinaison est bloquée.
    pub eleves: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffreChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombinaisonsDto {
    pub offres: Vec<OffreChoixDto>,
    pub combinaisons: Vec<CombinaisonDto>,
    pub eleves_bloques: i64,
}

/// Ce qu'un scénario change par rapport à la structure actuelle.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContenuScenarioDto {
    /// Nombre de classes par niveau.
    #[serde(default)]
    pub classes: BTreeMap<Uuid, u16>,
    /// Nombre de classes ou de groupes par offre (zéro : offre non proposée).
    #[serde(default)]
    pub structures: BTreeMap<Uuid, u16>,
    /// Heures dédoublées par offre.
    #[serde(default)]
    pub dedoublements: BTreeMap<Uuid, f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScenarioSaisieDto {
    pub annee_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub contenu: ContenuScenarioDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioDto {
    pub id: Uuid,
    pub libelle: String,
    pub contenu: ContenuScenarioDto,
    pub besoin: f64,
    /// Dotation moins besoin : négatif, il manque des heures.
    pub ecart: f64,
    pub retenu: bool,
    pub presente_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NiveauScenarioDto {
    pub id: Uuid,
    pub libelle: String,
    pub classes: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OffreScenarioDto {
    pub id: Uuid,
    pub libelle: String,
    /// Offre suivie en classe entière (sinon en groupes).
    pub en_classe: bool,
}

/// `GET /structure/scenarios?annee_id=` : la base actuelle et les scénarios enregistrés.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScenariosDto {
    pub niveaux: Vec<NiveauScenarioDto>,
    pub offres: Vec<OffreScenarioDto>,
    pub besoin_actuel: f64,
    pub dotation: f64,
    pub scenarios: Vec<ScenarioDto>,
}
