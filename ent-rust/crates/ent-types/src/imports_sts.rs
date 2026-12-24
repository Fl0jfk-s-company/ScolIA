//! Import STS-web de la structure (socle 9, lot X6, statut expérimental) : divisions, groupes,
//! matières et services d'un export `sts_emp`.
//!
//! Deux appels avec le même corps : l'**aperçu** (`POST /imports/sts-structure/apercu`, aucune
//! écriture) et la **validation** (`POST /imports/sts-structure/valider`, relit le fichier et
//! crée ce qui manque, sans jamais modifier ni supprimer l'existant : rejouable sans doublon).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportStsBody {
    pub nom_fichier: String,
    /// `sts_emp_<UAI>_<année>.xml`, en base64 (l'encodage d'origine est conservé).
    pub sts_xml_b64: String,
    /// Accepter un fichier d'une autre année scolaire que l'année courante (préparation de rentrée).
    #[serde(default)]
    pub annee_differente_autorisee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvertissementStsDto {
    pub code: String,
    pub message: String,
}

/// Rapport de lecture : aucun nom d'agent, ni NUMEN, ni date de naissance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportStsDto {
    pub uai: Option<String>,
    /// L'UAI du fichier correspond à celle d'un site de l'établissement.
    pub uai_confirmee: bool,
    pub annee: Option<i32>,
    pub nb_divisions: i32,
    pub nb_groupes: i32,
    pub nb_matieres: i32,
    pub nb_services: i32,
    pub nb_enseignants: i32,
    pub nb_doublons_ignores: i32,
    pub nb_services_sans_enseignant: i32,
    pub nb_services_sans_cible: i32,
    pub nb_services_sans_matiere: i32,
    pub nb_matieres_inconnues: i32,
    pub nb_cibles_inconnues: i32,
    pub nb_avertissements: i32,
    pub avertissements: Vec<AvertissementStsDto>,
    pub notes: Vec<String>,
}

/// Ligne de structure : `genre` = `division`, `groupe` ou `matiere`.
/// `statut` : `a_creer`, `existant`, `cree` (après validation).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneStructureStsDto {
    pub genre: String,
    pub code: String,
    pub libelle: String,
    pub statut: String,
    pub detail: Option<String>,
}

/// Ligne de service. `statut` : `a_creer`, `existant`, `cree`, `enseignant_non_rattache`,
/// `enseignant_inactif` (compte sans rôle de personnel) ou `cible_impossible`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneServiceStsDto {
    pub enseignant_id_sts: String,
    /// Nom d'usage et prénom tels que dans le fichier, pour reconnaître l'enseignant à rattacher.
    pub enseignant_nom: Option<String>,
    pub matiere_code: String,
    pub matiere_libelle: String,
    /// `division` ou `groupe`.
    pub cible_nature: String,
    pub cible_code: String,
    /// Heures hebdomadaires en centièmes d'heure (350 = 3 h 30).
    pub heures_centiemes: Option<i32>,
    pub statut: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanStsDto {
    pub divisions_nouvelles: i32,
    pub divisions_existantes: i32,
    pub groupes_nouveaux: i32,
    pub groupes_existants: i32,
    pub matieres_nouvelles: i32,
    pub matieres_existantes: i32,
    pub services_nouveaux: i32,
    pub services_existants: i32,
    pub services_non_rattaches: i32,
    pub services_impossibles: i32,
}

/// Réponse de l'aperçu **et** de la validation (`applique` distingue les deux).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuStsDto {
    pub applique: bool,
    pub rapport: RapportStsDto,
    pub bilan: BilanStsDto,
    pub structure: Vec<LigneStructureStsDto>,
    pub services: Vec<LigneServiceStsDto>,
}
