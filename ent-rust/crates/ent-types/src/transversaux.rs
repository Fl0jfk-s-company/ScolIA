//! Enseignements transversaux : programme par niveau, positionnement des intervenants, validation.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Niveaux du programme, dans l'ordre.
pub const NIVEAUX: [&str; 7] = ["6e", "5e", "4e", "3e", "2nde", "1ere", "tle"];

pub fn libelle_niveau(n: &str) -> &str {
    match n {
        "6e" => "6e",
        "5e" => "5e",
        "4e" => "4e",
        "3e" => "3e",
        "2nde" => "Seconde",
        "1ere" => "Première",
        "tle" => "Terminale",
        _ => n,
    }
}

pub fn libelle_etat(e: &str) -> &'static str {
    match e {
        "valide" => "Validé",
        "a_modifier" => "À modifier",
        "refuse" => "Refusé",
        "retire" => "Retiré",
        _ => "En attente",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonneTrvDto {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClasseTrvDto {
    pub classe_id: Uuid,
    pub code: String,
    /// Niveau du programme, quand il se reconnaît.
    pub niveau: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionnementDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub classe: String,
    pub user_id: Uuid,
    pub nom: String,
    pub idee: String,
    pub date_seance: Option<NaiveDate>,
    pub etat: String,
    pub commentaire: String,
    /// La personne connectée est l'intervenant.
    pub mien: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeanceTrvDto {
    pub id: Uuid,
    pub niveau: String,
    pub numero: i16,
    pub theme: String,
    pub intervenant: String,
    pub qui: String,
    pub discipline: Option<String>,
    pub mixte: bool,
    /// La personne connectée peut se positionner elle-même.
    pub ouverte_a_moi: bool,
    pub positionnements: Vec<PositionnementDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomaineTrvDto {
    pub id: Uuid,
    pub libelle: String,
    pub description: String,
    pub responsables: Vec<PersonneTrvDto>,
    /// La personne connectée valide et positionne dans ce domaine.
    pub je_pilote: bool,
    pub seances: Vec<SeanceTrvDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EcranTransversauxDto {
    pub domaines: Vec<DomaineTrvDto>,
    pub classes: Vec<ClasseTrvDto>,
    /// Personnels proposables ; vide pour qui ne pilote aucun domaine.
    pub personnels: Vec<PersonneTrvDto>,
    /// Direction ou administration : crée les domaines et nomme les responsables.
    pub administre: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DomaineTrvBody {
    pub libelle: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub responsables: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeanceTrvBody {
    pub domaine_id: Uuid,
    pub niveau: String,
    pub numero: i16,
    pub theme: String,
    #[serde(default)]
    pub intervenant: String,
    pub qui: String,
    #[serde(default)]
    pub discipline: Option<String>,
    #[serde(default = "vrai")]
    pub mixte: bool,
}

fn vrai() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionnerBody {
    pub seance_id: Uuid,
    pub classe_id: Uuid,
    /// Un responsable positionne un collègue ; absent : soi-même.
    #[serde(default)]
    pub intervenant_id: Option<Uuid>,
    #[serde(default)]
    pub idee: String,
    #[serde(default)]
    pub date_seance: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModifierPositionnementBody {
    pub idee: String,
    pub date_seance: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionTrvBody {
    /// `valider`, `a_modifier` ou `refuser`.
    pub action: String,
    #[serde(default)]
    pub commentaire: String,
}
