//! Réglages de l'établissement : fiche (`/structure/profil`), registre de paramètres
//! (`/structure/parametres`), préréglages et délégué à la protection des données (`/rgpd/dpo`).
//! Même JSON qu'`ent-db::structure_etab` et `ent-db::conservation_regles`.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Semaine type : jour (`lun` … `dim`) vers demi-journées (`matin`, `apres_midi`).
pub type SemaineDto = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilDto {
    pub nom_officiel: String,
    pub nom_usage: Option<String>,
    pub logo_document_id: Option<Uuid>,
    pub uai: Option<String>,
    pub secteur: String,
    pub contrat_type: Option<String>,
    pub degres: Vec<String>,
    pub types: Vec<String>,
    pub academie_code: Option<String>,
    pub departement_code: Option<String>,
    pub zone_calendrier: Option<String>,
    pub regime_local: Option<String>,
    pub tutelle_libelle: Option<String>,
    pub adresse: Option<String>,
    pub telephone: Option<String>,
    pub courriel_contact: Option<String>,
    pub jours_ouvres: SemaineDto,
    pub version: i32,
    pub fuseau: String,
}

/// Saisie complète de la fiche (remplacement) ; les champs non proposés à l'écran sont repris
/// de la fiche lue pour ne rien effacer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfilSaisieDto {
    pub nom_officiel: String,
    pub nom_usage: Option<String>,
    pub logo_document_id: Option<Uuid>,
    pub uai: Option<String>,
    pub secteur: String,
    pub contrat_type: Option<String>,
    pub degres: Vec<String>,
    pub types: Vec<String>,
    pub academie_code: Option<String>,
    pub departement_code: Option<String>,
    pub zone_calendrier: Option<String>,
    pub regime_local: Option<String>,
    pub tutelle_libelle: Option<String>,
    pub adresse: Option<String>,
    pub telephone: Option<String>,
    pub courriel_contact: Option<String>,
    pub jours_ouvres: Option<SemaineDto>,
    pub version_attendue: Option<i32>,
}

/// Paramètre du registre avec sa valeur effective.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ParametreDto {
    pub cle: String,
    pub libelle: String,
    /// `entier`, `booleen` ou `heure`.
    pub type_param: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub defaut: Value,
    pub valeur: Value,
    pub personnalise: bool,
    pub version: i32,
    pub modifie_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PrereglageDto {
    pub code: String,
    pub libelle: String,
}

/// Effet d'un préréglage : ce qui sera posé, et ce qui est déjà personnalisé et donc conservé.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ApercuPrereglageDto {
    pub code: String,
    pub applique: bool,
    pub champs: Value,
    pub parametres: Vec<(String, Value)>,
    pub parametres_conserves: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DpoDto {
    pub dpo_nomme: bool,
    pub dpo_nom: Option<String>,
    pub dpo_contact: Option<String>,
    pub dpo_externe: Option<bool>,
}

/// Profil de procédure disciplinaire (`/discipline/profil`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfilDisciplineDto {
    pub cadre: String,
    pub delai_defense_jours: i16,
    pub jours_mode: String,
    pub delai_convocation_jours: i16,
    pub conseil_consultatif: bool,
    pub recours_interne: bool,
    pub exclusion_cours_alerte_minutes: i16,
}
