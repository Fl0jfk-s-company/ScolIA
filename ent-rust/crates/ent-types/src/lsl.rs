//! Livret scolaire du lycée (socle 23, lot B11).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslAppreciationDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: String,
    pub texte: Option<String>,
    /// `brouillon` ou `validee`.
    pub etat: Option<String>,
    /// 0 tant que rien n'est saisi ; à renvoyer à l'enregistrement.
    pub version: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslCoursDto {
    pub cours_id: Uuid,
    pub libelle: String,
    pub eleves: Vec<LslAppreciationDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslAppreciationSaisieDto {
    pub cours_id: Uuid,
    pub eleve_id: Uuid,
    pub texte: String,
    pub valider: bool,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslClasseDto {
    pub classe_id: Uuid,
    pub libelle: String,
    /// `premiere` ou `terminale`.
    pub niveau: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslEngagementDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslDemandeDto {
    pub id: Uuid,
    pub message: String,
    pub demandee_le: DateTime<Utc>,
    pub reponse: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Enseignements sans moyenne annuelle (voies générale et technologique).
    pub moyennes_manquantes: Vec<String>,
    /// Enseignements sans appréciation annuelle validée.
    pub appreciations_manquantes: Vec<String>,
    pub avis: Option<String>,
    pub vise: bool,
    /// L'avis a changé depuis le visa.
    pub a_revoir: bool,
    pub engagements: Vec<LslEngagementDto>,
    pub demandes: Vec<LslDemandeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslSuiviDto {
    pub classe_id: Uuid,
    pub libelle: String,
    /// En terminale le conseil arrête toujours un avis ; en première, seulement le cas échéant.
    pub avis_attendu: bool,
    /// Faux pour le CPE : il ne voit que les engagements.
    pub controle: bool,
    pub peut_viser: bool,
    pub peut_engagements: bool,
    pub peut_exporter: bool,
    pub eleves: Vec<LslEleveDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LslMoiDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Absent tant que l'avis n'est pas visé.
    pub avis: Option<String>,
    pub vise_le: Option<DateTime<Utc>>,
    pub engagements: Vec<String>,
    pub demandes: Vec<LslDemandeDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LslEngagementSaisieDto {
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LslVisaSaisieDto {
    /// L'avis que le chef d'établissement a sous les yeux.
    pub avis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LslTexteDto {
    pub texte: String,
}

/// Libellé d'un avis pour l'examen (les trois libellés sont fixés par l'arrêté).
pub fn libelle_avis(code: &str) -> &'static str {
    match code {
        "tres_favorable" => "Très favorable",
        "favorable" => "Favorable",
        "doit_faire_ses_preuves" => "Doit faire ses preuves",
        _ => "",
    }
}
