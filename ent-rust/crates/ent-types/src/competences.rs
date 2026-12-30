//! Compétences (socle 22, lot C1) : types partagés avec le web. Routes `ent-api/src/competences_c1.rs`. Aucune logique
//! métier : le serveur décide (droits, publication, figeage), l'écran affiche et contrôle la saisie avant l'envoi.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Modes de suivi d'un niveau (liste fermée, la même qu'`ent-db::competences_c1` : un test de parité le vérifie).
pub const MODES: [&str; 3] = ["notes", "positionnements", "les_deux"];
/// Échelles de lecture d'un positionnement choisies par l'établissement.
pub const ECHELLES: [&str; 2] = ["maitrise", "atteinte"];
/// Méthodes de synthèse d'une période.
pub const METHODES: [&str; 2] = ["plus_recent", "meilleur"];
/// Natures d'un élément de référentiel.
pub const NATURES: [&str; 3] = ["bloc", "competence", "item"];
/// Longueur maximale d'un code (octets).
pub const CODE_MAX: usize = 40;
pub const LIBELLE_REFERENTIEL_MAX: usize = 160;
pub const LIBELLE_ELEMENT_MAX: usize = 300;
/// Bornes des paramètres d'un niveau.
pub const SEUIL_MIN: i16 = 1;
pub const SEUIL_MAX: i16 = 10;
pub const OUVERTURE_MAX: i16 = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposanteDto {
    pub code: String,
    pub domaine: i16,
    pub libelle_officiel: String,
    pub ordre: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiveauEchelleDto {
    pub rang: i16,
    pub code: String,
    pub libelle: String,
    pub equivalent_maitrise: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchelleDto {
    pub code: String,
    pub libelle: String,
    pub modifiable: bool,
    pub niveaux: Vec<NiveauEchelleDto>,
}

/// Échelles qu'un élément peut imposer (lot C7a) : CECRL (langues vivantes), LSL (lycée), acquis (diplôme).
pub const ECHELLES_ELEMENT: [&str; 3] = ["cecrl", "lsl", "acquis"];

/// `GET/PUT /competences/elements/{id}/echelle` : échelle propre d'un élément ; `None` : l'élément suit l'échelle de l'année.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchelleElementDto {
    pub element_id: Uuid,
    #[serde(default)]
    pub echelle: Option<String>,
}

/// Corps de `PUT /competences/elements/{id}/echelle`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinirEchelleElementDto {
    pub echelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestationTypeDto {
    pub code: String,
    pub libelle: String,
    pub niveau_habituel: String,
    pub source_texte: String,
}

/// `GET /competences/national` : référentiel fourni par ScolIA, en lecture seule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentielNationalDto {
    pub composantes: Vec<ComposanteDto>,
    pub echelles: Vec<EchelleDto>,
    pub attestations: Vec<AttestationTypeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDto {
    pub id: Uuid,
    pub numero: i32,
    /// `brouillon`, `publiee` ou `retiree`.
    pub etat: String,
    pub valable_du: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub publie_le: Option<DateTime<Utc>>,
    pub nb_elements: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentielDto {
    pub id: Uuid,
    pub origine: String,
    pub code: String,
    pub libelle: String,
    pub matiere_id: Option<Uuid>,
    pub diplome_code: Option<String>,
    pub versions: Vec<VersionDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementDto {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub nature: String,
    pub code: String,
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
    pub adapte: bool,
    pub ordre: i32,
    pub retire_le: Option<DateTime<Utc>>,
    pub niveaux: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDetailDto {
    pub referentiel_id: Uuid,
    pub version: VersionDto,
    pub elements: Vec<ElementDto>,
    /// L'acteur peut créer des éléments adaptés : gestion des référentiels ou coordonnateur d'un dispositif.
    #[serde(default)]
    pub peut_adapter: bool,
}

/// Corps de `POST /competences/elements/{id}/adaptation` (élément adapté d'un élément ordinaire, sur un brouillon).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterElementDto {
    pub code: String,
    pub libelle_officiel: String,
    /// À défaut : le libellé famille de l'élément ordinaire.
    pub libelle_famille: Option<String>,
}

/// Élément adapté créé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementAdapteDto {
    pub id: Uuid,
    pub ordinaire_element_id: Uuid,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametreDto {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub mode: String,
    pub echelle_code: String,
    pub methode_synthese: String,
    pub seuil_elements: i16,
    pub ouverture_bilan_jours: i16,
    /// Figé au premier arrêt des notes : plus modifiable (R-C4).
    pub fige: bool,
    pub version: i32,
}

/// Corps de `POST /competences/referentiels`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauReferentielDto {
    pub code: String,
    pub libelle: String,
    pub matiere_id: Option<Uuid>,
    pub diplome_code: Option<String>,
}

/// Corps de `POST /competences/versions/{id}/elements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelElementDto {
    pub parent_id: Option<Uuid>,
    pub nature: String,
    pub code: String,
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
    pub ordre: Option<i32>,
    #[serde(default)]
    pub niveaux: Vec<Uuid>,
}

/// Corps de `PUT /competences/elements/{id}` (brouillon seulement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierElementDto {
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
    pub ordre: Option<i32>,
    #[serde(default)]
    pub niveaux: Vec<Uuid>,
}

/// Corps de `PUT /competences/parametres`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageParametreDto {
    pub annee_id: Uuid,
    pub niveau_id: Uuid,
    pub mode: String,
    pub echelle_code: String,
    pub methode_synthese: String,
    pub seuil_elements: Option<i16>,
    pub ouverture_bilan_jours: Option<i16>,
}
