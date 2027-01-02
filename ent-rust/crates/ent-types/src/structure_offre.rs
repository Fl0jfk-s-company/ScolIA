//! Matières et offre d'enseignements (socle 5, lot S5) : JSON des routes `/structure/matieres` et
//! `/structure/offres` d'`ent-api` (types serveur : `ent-db::structure_offre`). Les droits
//! (`referentiel.lire` / `referentiel.gerer`) et toutes les validations restent côté serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une matière du référentiel de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MatiereDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub libelle_court: Option<String>,
    #[serde(default)]
    pub couleur: Option<String>,
    #[serde(default)]
    pub famille: Option<String>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub code_national: Option<String>,
    #[serde(default)]
    pub source_nomenclature: Option<String>,
    #[serde(default)]
    pub archivee_le: Option<DateTime<Utc>>,
}

/// Création d'une matière (`POST /structure/matieres`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatiereSaisieDto {
    pub code: String,
    pub libelle: String,
    pub libelle_court: Option<String>,
    pub couleur: Option<String>,
    pub famille: Option<String>,
    pub code_national: Option<String>,
}

/// Modification (`PUT /structure/matieres/{id}`) : champ absent = inchangé, chaîne vide = effacer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MatiereModifDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle_court: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub couleur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub famille: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_national: Option<String>,
}

/// Prérequis d'une offre.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PrerequisDto {
    pub id: Uuid,
    pub r#type: String,
    #[serde(default)]
    pub prerequis_offre_id: Option<Uuid>,
    #[serde(default)]
    pub prerequis_matiere_id: Option<Uuid>,
    pub bloquant: bool,
}

/// Une offre d'enseignement d'une année scolaire.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OffreDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    pub modalite: String,
    #[serde(default)]
    pub code_modalite_election: Option<String>,
    pub admission: String,
    pub hors_contrat: bool,
    #[serde(default)]
    pub capacite: Option<i32>,
    pub ouvert_aux_voeux: bool,
    pub public_type: String,
    #[serde(default)]
    pub date_limite_choix: Option<NaiveDate>,
    pub ordre: i16,
    pub source: String,
    #[serde(default)]
    pub ferme_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ferme_motif: Option<String>,
    #[serde(default)]
    pub niveau_ids: Vec<Uuid>,
    #[serde(default)]
    pub mef_ids: Vec<Uuid>,
    #[serde(default)]
    pub groupe_ids: Vec<Uuid>,
    #[serde(default)]
    pub prerequis: Vec<PrerequisDto>,
    /// Enseignements acceptés et toujours suivis.
    pub nb_suivis: i64,
    /// Choix en attente de décision.
    pub nb_en_attente: i64,
}

/// Corps de `POST /structure/offres/{id}/fermer` : sans `confirmer`, aperçu seulement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FermetureOffreDto {
    pub motif: String,
    pub effet: Option<NaiveDate>,
    pub confirmer: bool,
}

/// Réponse de la fermeture : aperçu (`ferme = false`) ou effet. La liste des élèves touchés, que le
/// serveur réserve à qui ferme, n'est volontairement pas reprise : l'écran n'affiche que des nombres.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuFermetureDto {
    pub offre_id: Uuid,
    pub ferme: bool,
    pub nb_acceptes: i64,
    pub nb_en_attente: i64,
}

// ───────────────────────── Création et réglages d'une offre ─────────────────────────

/// Création d'une offre (`POST /structure/offres`). Les champs facultatifs absents prennent la valeur du serveur
/// (admission libre, public groupe, ordre 0).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OffreSaisieDto {
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub matiere_id: Option<Uuid>,
    pub modalite: String,
    pub code_modalite_election: Option<String>,
    pub admission: Option<String>,
    pub hors_contrat: bool,
    pub capacite: Option<i32>,
    pub ouvert_aux_voeux: bool,
    pub public_type: Option<String>,
    pub date_limite_choix: Option<NaiveDate>,
    pub ordre: Option<i16>,
    pub niveau_ids: Vec<Uuid>,
    pub mef_ids: Vec<Uuid>,
}

/// Modification (`PUT /structure/offres/{id}`) : champ absent = inchangé, `retirer_*` efface une valeur facultative,
/// des cibles fournies remplacent les précédentes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OffreModifDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matiere_id: Option<Uuid>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retirer_matiere: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modalite: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_modalite_election: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admission: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hors_contrat: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacite: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retirer_capacite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ouvert_aux_voeux: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_limite_choix: Option<NaiveDate>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retirer_date_limite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordre: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub niveau_ids: Option<Vec<Uuid>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mef_ids: Option<Vec<Uuid>>,
}

/// Corps de `POST /structure/offres/{id}/groupes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupeOffreDto {
    pub groupe_id: Uuid,
}

/// Prérequis à ajouter (`POST /structure/offres/{id}/prerequis`) : `offre_meme_annee` (avec `prerequis_offre_id`) ou
/// `matiere_annee_precedente` (avec `prerequis_matiere_id`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrerequisSaisieDto {
    pub r#type: String,
    pub prerequis_offre_id: Option<Uuid>,
    pub prerequis_matiere_id: Option<Uuid>,
    pub bloquant: bool,
}

// ───────────────────────── Règles de choix et incompatibilités ─────────────────────────

/// Règle de choix : « entre `min` et `max` enseignements parmi ces offres ».
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RegleChoixDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub mef_id: Option<Uuid>,
    pub libelle: String,
    #[serde(default)]
    pub offre_ids: Vec<Uuid>,
    pub min: i16,
    #[serde(default)]
    pub max: Option<i16>,
    pub bloquant: bool,
    #[serde(default)]
    pub archivee_le: Option<DateTime<Utc>>,
}

/// Création d'une règle (`POST /structure/regles-choix`) ; niveau et MEF s'excluent, tous deux absents = toute l'année.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegleChoixSaisieDto {
    pub annee_id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub mef_id: Option<Uuid>,
    pub libelle: String,
    pub offre_ids: Vec<Uuid>,
    pub min: i16,
    pub max: Option<i16>,
    pub bloquant: bool,
}

/// Deux offres qu'on ne peut pas suivre ensemble.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IncompatibiliteDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub offre_a: Uuid,
    pub offre_b: Uuid,
    #[serde(default)]
    pub motif: Option<String>,
    pub bloquant: bool,
    #[serde(default)]
    pub archivee_le: Option<DateTime<Utc>>,
}

/// Corps de `POST /structure/incompatibilites`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncompatibiliteSaisieDto {
    pub offre_a: Uuid,
    pub offre_b: Uuid,
    pub motif: Option<String>,
    pub bloquant: bool,
}

/// STR-38 — `POST /structure/matieres/{id}/fusionner`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusionnerMatiereDto {
    pub cible_id: Uuid,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneFusionDto {
    /// Table concernée ; le libellé affiché est choisi par l'écran.
    pub domaine: String,
    pub nombre: i64,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportFusionDto {
    pub apercu: bool,
    #[serde(default)]
    pub fusion_id: Option<Uuid>,
    pub source: String,
    pub cible: String,
    pub deplacees: Vec<LigneFusionDto>,
    pub laissees: Vec<LigneFusionDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusionDto {
    pub id: Uuid,
    pub source: String,
    pub cible: String,
    pub fait_le: DateTime<Utc>,
    #[serde(default)]
    pub annulee_le: Option<DateTime<Utc>>,
    pub defaisable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefusionDto {
    pub rendues: i64,
    pub changees: i64,
}

/// `POST /structure/matieres/importer` (STR-37) : un export STS-web, ou des lignes « code;libellé », en base64.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImporterMatieresDto {
    pub contenu_base64: String,
    /// Codes retenus à la validation ; absent : toutes les nouvelles.
    #[serde(default)]
    pub codes: Option<Vec<String>>,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImportMatiereDto {
    pub code: String,
    pub libelle: String,
    /// Pourquoi la ligne ne sera pas créée ; absent : nouvelle matière.
    pub ecartee: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportImportMatieresDto {
    pub lignes: Vec<LigneImportMatiereDto>,
    pub creees: u32,
}
