//! I10 : les contacts (familles intéressées qui n'ont pas encore de dossier) et leur entonnoir jusqu'au dossier.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `(code, libellé)`.
pub const ORIGINES_CONTACT: [(&str, &str); 6] = [
    ("porte_ouverte", "Portes ouvertes"),
    ("site", "Site internet"),
    ("telephone", "Téléphone"),
    ("visite", "Visite sur place"),
    ("recommandation", "Recommandation"),
    ("autre", "Autre"),
];

/// Étapes de l'entonnoir ; `dossier` est déduit (un dossier porte la même adresse e-mail), jamais saisi.
pub const ETAPES_CONTACT: [(&str, &str); 5] = [
    ("nouveau", "À rappeler"),
    ("recontacte", "Recontacté"),
    ("visite", "Visite faite"),
    ("abandonne", "Sans suite"),
    ("dossier", "Dossier déposé"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactInscriptionBody {
    pub nom: String,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub enfant_prenom: Option<String>,
    #[serde(default)]
    pub niveau_vise: Option<String>,
    #[serde(default)]
    pub annee_visee: Option<String>,
    pub origine: String,
    #[serde(default)]
    pub note: Option<String>,
    /// Étape saisie (`nouveau` à la création ; jamais `dossier`).
    #[serde(default)]
    pub etape: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactInscriptionDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub enfant_prenom: Option<String>,
    pub niveau_vise: Option<String>,
    pub annee_visee: Option<String>,
    pub origine: String,
    pub note: Option<String>,
    /// `nouveau`, `recontacte`, `visite`, `abandonne` ou `dossier`.
    pub etape: String,
    pub cree_le: DateTime<Utc>,
}

/// Campagne montrée sur la page publique d'inscription (sans compte) : rien d'interne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagnePubliqueDto {
    pub libelle: String,
    pub annee_cible: String,
    pub date_limite: Option<NaiveDate>,
    pub message: Option<String>,
    pub niveaux: Vec<String>,
}

/// « Demander des informations » : devient un contact d'origine « Site internet ».
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeInformationBody {
    pub nom: String,
    pub email: String,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub enfant_prenom: Option<String>,
    #[serde(default)]
    pub niveau_vise: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    /// Champ piège, invisible : un robot le remplit, sa demande est ignorée.
    #[serde(default)]
    pub site_web: String,
}

/// `POST /inscriptions/campagnes/{id}/page-publique`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibiliteCampagneBody {
    pub visible: bool,
}
