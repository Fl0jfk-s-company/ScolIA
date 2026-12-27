//! Emploi du temps (contrat de `GET /edt/mes-creneaux`). Copie fidèle de `ent-api/src/dto.rs`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Créneau d'emploi du temps. `jour_semaine` : 1 = lundi … 7 = dimanche (ISO).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdtCreneauDto {
    pub id: Uuid,
    pub classe: String,
    pub matiere_libelle: String,
    pub prof_user_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prof_label: Option<String>,
    pub jour_semaine: i16,
    pub heure_debut: String,
    pub heure_fin: String,
    pub salle: Option<String>,
    pub semaine_ab: String,
}

/// Corps de `POST /edt/import`. `format` : `pronote` (courriel du professeur, jours en français).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportEdtBody {
    pub csv: String,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatImportEdtDto {
    pub lines: usize,
    pub ok_count: usize,
    pub conflicts: usize,
    pub dry_run: bool,
    #[serde(default)]
    pub deja_presents: usize,
    #[serde(default)]
    pub messages: Vec<String>,
}

/// Correspondances choisies par l'établissement : nom lu dans le fichier → valeur ScolIA
/// (courriel pour un professeur, code pour une classe ou une salle, libellé pour une matière).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrespondancesEdtDto {
    #[serde(default)]
    pub professeurs: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub classes: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub matieres: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub salles: std::collections::BTreeMap<String, String>,
}

/// Corps de `POST /edt/logiciels/import`. `format` : `asc`, `fet` ou `fet_csv`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportEdtLogicielBody {
    pub format: String,
    pub contenu_b64: String,
    #[serde(default)]
    pub correspondances: CorrespondancesEdtDto,
    pub dry_run: bool,
}

/// Proposition (aperçu) ou bilan d'application d'un import de logiciel d'emploi du temps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionEdtDto {
    pub dry_run: bool,
    /// Séances lues dans le fichier.
    pub lues: usize,
    /// Créneaux qui seraient (ou ont été) ajoutés.
    pub nouveaux: Vec<String>,
    pub deja_presents: usize,
    pub ajoutes: usize,
    pub conflits: Vec<String>,
    /// Séances du fichier non reprises, avec la raison.
    pub ecartees: Vec<String>,
    /// Créneaux en place pour les classes du fichier, absents du fichier (jamais supprimés).
    pub absents_du_fichier: Vec<String>,
}

/// Réponse de `GET /edt/logiciels/export`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportEdtDto {
    pub nom_fichier: String,
    pub contenu: String,
}
