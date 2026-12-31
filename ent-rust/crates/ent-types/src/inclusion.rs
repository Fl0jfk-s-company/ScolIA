//! Inclusion (socle 35) : types partagés avec le web. Routes `ent-api/src/inclusion_in1.rs`. Aucune logique métier.

use serde::{Deserialize, Serialize};

/// Capacités de l'appelant dans l'inclusion (`GET /inclusion/mes-acces`) : sert à composer le menu, jamais à
/// décider (chaque route revérifie). `gestion` vaut `droit` (direction), `referent` ou rien.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesAccesInclusionDto {
    #[serde(default)]
    pub gestion: Option<String>,
    #[serde(default)]
    pub coordonnateur_upe2a: bool,
    #[serde(default)]
    pub accompagnant: bool,
    #[serde(default)]
    pub lecture_mesures: bool,
    #[serde(default)]
    pub famille: bool,
    #[serde(default)]
    pub eleve: bool,
    #[serde(default)]
    pub invite: bool,
}

/// Documents pour lesquels un modèle traduit peut être validé (liste fermée, la même que `ent-db::inclusion_in8d::DOCUMENTS` :
/// un test de parité le vérifie).
pub const DOCUMENTS_MODELES: [&str; 5] = [
    "convocation_reunion",
    "invitation_ess",
    "information_dispositif",
    "accord_famille",
    "compte_rendu_reunion",
];

/// Longueur maximale du texte d'un modèle, en points de code (comme `ent-db`).
pub const TEXTE_MODELE_MAX: usize = 8000;

/// Dernière version validée d'un modèle (`GET /inclusion/modeles-traduits`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeleTraduitDto {
    pub id: uuid::Uuid,
    pub code: String,
    pub langue: String,
    pub version: i32,
    pub texte: String,
    pub valide_le: chrono::DateTime<chrono::Utc>,
}

/// Corps de `POST /inclusion/modeles-traduits` : crée la version suivante (inaltérable).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauModeleTraduitDto {
    pub code: String,
    pub langue: String,
    pub texte: String,
}

/// Une mesure du catalogue servie à une personne (libellé du catalogue seulement : ni dispositif, ni piste, ni diagnostic).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureServieDto {
    pub code: String,
    pub libelle: String,
}

/// Un élève de mes classes qui a des mesures en vigueur (`GET /inclusion/mes-eleves-amenages`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveAmenageDto {
    pub eleve_id: uuid::Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub mesures: Vec<MesureServieDto>,
    /// J'ai accusé lecture de toutes les versions en vigueur de cet élève.
    #[serde(default)]
    pub lu: bool,
}

/// Corps de `POST /inclusion/mesures/lecture` : l'ouverture vaut accusé de lecture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccuserLectureDto {
    pub eleve_id: uuid::Uuid,
}

/// Plage d'accompagnement (`jour_semaine` de 1 = lundi à 7 = dimanche).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlageDto {
    pub nature: String,
    pub jour_semaine: i16,
    pub debut: chrono::NaiveTime,
    pub fin: chrono::NaiveTime,
}

/// Un élève que j'accompagne (`GET /inclusion/mes-accompagnes`, affectation en cours).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonAccompagneDto {
    pub accompagnement_id: uuid::Uuid,
    pub eleve_id: uuid::Uuid,
    pub nom: String,
    pub prenom: String,
    pub type_accompagnement: String,
    #[serde(default)]
    pub plages: Vec<PlageDto>,
    #[serde(default)]
    pub mesures: Vec<MesureServieDto>,
}

/// Longueur maximale d'une note d'accompagnement, en points de code (comme `ent-db::inclusion_in4a::NOTE_MAX`).
pub const NOTE_ACCOMPAGNEMENT_MAX: usize = 600;

/// Note d'un accompagnant sur ce qui aide l'élève en classe (`GET /inclusion/accompagnements/{id}/notes`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteAccompagnementDto {
    pub id: uuid::Uuid,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub texte: String,
}

/// Corps de `POST /inclusion/accompagnements/{id}/notes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleNoteDto {
    pub texte: String,
}

/// Avis possibles de l'élève sur une mesure (liste fermée, la même que `ent-db::inclusion_in11b::AVIS`).
pub const AVIS_ELEVE: [&str; 3] = ["aide", "gene", "ne_sait_pas"];

/// Une mesure expliquée avec des mots simples (`GET /inclusion/mes-mesures?eleve=`). `avis` n'est jamais rendu à la
/// famille : seul l'élève lit son propre dernier avis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaMesureDto {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub explication: String,
    #[serde(default)]
    pub avis: Option<String>,
}

/// Corps de `POST /inclusion/mesures/retour` (élève seulement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DonnerRetourDto {
    pub eleve_id: uuid::Uuid,
    pub code: String,
    pub avis: String,
}

/// Décision d'une réunion diffusée (relevé codé, jamais le compte rendu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionReunionDto {
    pub decision: String,
    #[serde(default)]
    pub mesure_code: Option<String>,
    #[serde(default)]
    pub mesure_libelle: Option<String>,
}

/// Une convocation à une réunion de suivi (`GET /inclusion/mes-convocations`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaConvocationDto {
    pub reunion_id: uuid::Uuid,
    pub eleve_id: uuid::Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub jour: chrono::NaiveDate,
    #[serde(default)]
    pub heure: Option<chrono::NaiveTime>,
    #[serde(default)]
    pub lieu: Option<String>,
    pub statut: String,
    pub qualite: String,
    /// Présent seulement une fois la réunion diffusée.
    #[serde(default)]
    pub releve: Option<Vec<DecisionReunionDto>>,
    #[serde(default)]
    pub accuse_convocation: bool,
    #[serde(default)]
    pub accuse_releve: bool,
    /// Texte générique validé de la convocation dans la langue demandée, famille et élève seulement.
    #[serde(default)]
    pub modele_traduit: Option<ModeleTraduitDto>,
}

/// Réglages d'inclusion de l'établissement (`GET /inclusion/parametres`) ; `version` 0 = rien enregistré (défauts).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametresInclusionDto {
    pub mode_document: String,
    pub rappel_jours: i32,
    pub delai_convocation_jours: i32,
    #[serde(default)]
    pub organisation_aesh_code: Option<String>,
    #[serde(default)]
    pub organisation_aesh_libelle: Option<String>,
    pub version: i32,
}

/// Corps de `PUT /inclusion/parametres` : `version_lue` périmée = 409.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierParametresInclusionDto {
    pub version_lue: i32,
    pub mode_document: String,
    pub rappel_jours: i32,
    pub delai_convocation_jours: i32,
    pub organisation_aesh_code: Option<String>,
    pub organisation_aesh_libelle: Option<String>,
}
