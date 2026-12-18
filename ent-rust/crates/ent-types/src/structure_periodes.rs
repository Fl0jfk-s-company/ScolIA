//! Périodisations et grilles horaires versionnées (socle 5, lot S7) : JSON des routes
//! `/structure/periodisations*`, `/structure/periodes/{id}` et `/structure/grilles*` d'`ent-api` (types
//! serveur : `ent-db::structure_periodes` et `ent-db::structure_grilles`). Droits et validations côté serveur.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une période (trimestre, semestre ou période libre).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PeriodeStructureDto {
    pub id: Uuid,
    pub periodisation_id: Uuid,
    pub code: String,
    pub libelle: String,
    /// `trimestre`, `semestre`, `periode`.
    pub kind: String,
    pub ordre: i16,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    #[serde(default)]
    pub date_arret_notes: Option<NaiveDate>,
    #[serde(default)]
    pub date_conseil: Option<NaiveDate>,
}

/// Période saisie (modèle proposé par le serveur, ou création à la main).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeSaisieDto {
    pub code: String,
    pub libelle: String,
    pub kind: String,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    #[serde(default)]
    pub date_arret_notes: Option<NaiveDate>,
    #[serde(default)]
    pub date_conseil: Option<NaiveDate>,
}

/// Cible d'une périodisation : exactement un des quatre champs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CiblePeriodisationDto {
    pub id: Uuid,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub mef_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub defaut: bool,
}

/// Cible saisie (`PUT /structure/periodisations/{id}/cibles`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CibleSaisieDto {
    pub niveau_id: Option<Uuid>,
    pub mef_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub defaut: bool,
}

/// Une périodisation et ses périodes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PeriodisationDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub usage: String,
    pub origine: String,
    pub archivee: bool,
    #[serde(default)]
    pub cibles: Vec<CiblePeriodisationDto>,
    #[serde(default)]
    pub periodes: Vec<PeriodeStructureDto>,
}

/// Création (`POST /structure/annees/{id}/periodisations`) : un `modele` OU des `periodes` saisies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PeriodisationSaisieDto {
    pub code: String,
    pub libelle: String,
    /// `evaluation` ou `autre`.
    pub usage: String,
    pub modele: Option<String>,
    pub periodes: Option<Vec<PeriodeSaisieDto>>,
    pub cibles: Vec<CibleSaisieDto>,
}

/// Modification d'une période : champ absent = inchangé, `null` efface l'arrêt des notes ou le conseil.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PeriodeModifDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_debut: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_fin: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_arret_notes: Option<Option<NaiveDate>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_conseil: Option<Option<NaiveDate>>,
    pub ajuster_voisines: bool,
}

/// Modèle de périodes proposé pour une année.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModelePeriodesDto {
    pub modele: String,
    pub libelle: String,
    #[serde(default)]
    pub periodes: Vec<PeriodeSaisieDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ClasseSansPeriodisationDto {
    pub classe_id: Uuid,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PeriodisationIncompleteDto {
    pub periodisation_id: Uuid,
    pub code: String,
    pub raison: String,
}

/// Contrôle de l'année : chaque classe doit résoudre exactement une périodisation d'évaluation.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ControlePeriodisationDto {
    pub annee_id: Uuid,
    #[serde(default)]
    pub classes_sans_periodisation: Vec<ClasseSansPeriodisationDto>,
    #[serde(default)]
    pub periodisations_incompletes: Vec<PeriodisationIncompleteDto>,
    #[serde(default)]
    pub periodisations_sans_cible: Vec<Uuid>,
    pub ok: bool,
}

// ───────────────────────── Grilles horaires ─────────────────────────

/// Créneau saisi (`heure_debut` / `heure_fin` au format `HH:MM:SS`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CreneauSaisieDto {
    pub code: String,
    pub libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// `cours`, `pause`… (valeurs du serveur).
    pub nature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreneauGrilleStructureDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub nature: String,
    pub ordre: i16,
}

/// Cible d'une grille. Tout à vide = tout l'établissement, tous les jours.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CibleGrilleDto {
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    /// Jours ISO (1 = lundi … 7 = dimanche) ; absent = tous les jours.
    #[serde(default)]
    pub jours: Option<Vec<i16>>,
}

/// Une version de grille horaire.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GrilleStructureDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub valable_du: NaiveDate,
    #[serde(default)]
    pub valable_au: Option<NaiveDate>,
    pub coupure_demi_journee: NaiveTime,
    #[serde(default)]
    pub motif: Option<String>,
    pub origine: String,
    /// La version a commencé : elle est gelée.
    pub commencee: bool,
    #[serde(default)]
    pub cibles: Vec<CibleGrilleDto>,
    #[serde(default)]
    pub creneaux: Vec<CreneauGrilleStructureDto>,
}

/// Nouvelle version (`POST /structure/grilles`) : date d'effet aujourd'hui ou plus tard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GrilleSaisieDto {
    pub code: String,
    pub libelle: String,
    pub valable_du: NaiveDate,
    pub coupure_demi_journee: Option<NaiveTime>,
    pub motif: Option<String>,
    pub creneaux: Vec<CreneauSaisieDto>,
    pub cibles: Vec<CibleGrilleDto>,
}

/// Remplacement d'une version qui n'a pas commencé (`PUT /structure/grilles/{id}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GrilleModifDto {
    pub libelle: String,
    pub coupure_demi_journee: Option<NaiveTime>,
    pub motif: Option<String>,
    pub creneaux: Vec<CreneauSaisieDto>,
    pub cibles: Vec<CibleGrilleDto>,
}

/// Corps de `POST /structure/grilles/{code}/coupure`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CoupureGrilleDto {
    pub a_partir_du: NaiveDate,
    pub coupure: NaiveTime,
    pub motif: Option<String>,
}
