//! Socle 4 : demandes de changement des familles (lot A7), assurance scolaire et identifiants des
//! personnes (lot A10).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Contenu d'une demande ; seuls les champs utiles à la `cible` sont gardés par le serveur.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChampsDemandeDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adresse: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prenom: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telephone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assureur: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numero_contrat: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub garanties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub du: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
}

/// Corps de `POST /dossier/demandes-famille/mes`. `cible` : `adresse`, `contact_urgence`, `remise`,
/// `responsable`, `situation`, `assurance`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeFamilleBody {
    pub eleve_id: Uuid,
    pub cible: String,
    pub champs: ChampsDemandeDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeFamilleDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub cible: String,
    pub champs: ChampsDemandeDto,
    /// `en_attente`, `acceptee`, `refusee`, `retiree`.
    pub statut: String,
    pub decision_motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Personnel seulement : qui demande.
    pub demandeur: Option<String>,
    /// Personnel seulement : points à vérifier avant de décider.
    #[serde(default)]
    pub alertes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionDemandeBody {
    pub accepter: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceBody {
    pub assureur: String,
    #[serde(default)]
    pub numero_contrat: Option<String>,
    pub garanties: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceDto {
    pub id: Uuid,
    pub assureur: String,
    pub numero_contrat: Option<String>,
    pub garanties: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// `systeme` : `siecle_personne`, `onde_responsable`, `aaf_jointure`, `ancien_logiciel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentifiantPersonneBody {
    pub systeme: String,
    pub valeur: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentifiantPersonneDto {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub systeme: String,
    pub valeur: String,
}
