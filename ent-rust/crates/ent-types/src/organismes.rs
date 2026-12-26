//! Organismes tiers et leurs contacts (socle 4, lot A6, ADM-11). Routes `ent-api` `/organismes`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Création ou modification d'un organisme.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OrganismeSaisieBody {
    /// `ase`, `collectivite`, `employeur`, `association`, `mutuelle_assurance`, `etablissement_scolaire`, `autre`.
    #[serde(rename = "type")]
    pub type_: String,
    pub nom: String,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default = "vrai")]
    pub actif: bool,
}

fn vrai() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganismeContactDto {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    #[serde(default)]
    pub fonction: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganismeCompteDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganismeDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_: String,
    pub nom: String,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    pub actif: bool,
    /// Contacts en cours.
    #[serde(default)]
    pub contacts: Vec<OrganismeContactDto>,
    /// Comptes payeurs rattachés.
    #[serde(default)]
    pub comptes: Vec<OrganismeCompteDto>,
}

/// `GET /organismes` : les organismes et les comptes d'organisme encore à rattacher.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OrganismesDto {
    pub organismes: Vec<OrganismeDto>,
    #[serde(default)]
    pub comptes_libres: Vec<OrganismeCompteDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjouterContactOrganismeBody {
    pub personne_id: Uuid,
    #[serde(default)]
    pub fonction: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RattacherCompteBody {
    pub compte_id: Uuid,
}
