//! Calendrier de l'année, semaines A/B et fermetures exceptionnelles (socle 5, lot S3) : JSON des routes
//! `/structure/calendrier/*`, `/structure/semaines/*` et `/structure/fermetures/*` d'`ent-api` (types serveur :
//! `ent-db::structure_calendrier`). Droits (fermetures : direction et administrateur), validations, effets et
//! messages sont côté serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Cible d'un événement : exactement un champ renseigné (vide = tout l'établissement).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CibleEvenementDto {
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

/// Un événement du calendrier (vacances, férié, pont, fermeture, journée pédagogique…).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvenementCalendrierDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `matin` ou `apres_midi` : l'événement commence l'après-midi du premier jour.
    #[serde(default)]
    pub du_demi: Option<String>,
    /// `matin` ou `apres_midi` : l'événement finit le matin du dernier jour.
    #[serde(default)]
    pub au_demi: Option<String>,
    /// `sans_cours`, `sans_eleves`, `accueil_seulement`, `cours_modifies`, `informatif`.
    pub effet: String,
    pub origine: String,
    #[serde(default)]
    pub publie_familles: bool,
    #[serde(default)]
    pub publie_personnels: bool,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub jour_reference: Option<String>,
    #[serde(default)]
    pub services_touches: Vec<String>,
    #[serde(default)]
    pub conditionnelle: bool,
    #[serde(default)]
    pub levee_prevue_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub internes_presents: bool,
    pub version: i32,
    #[serde(default)]
    pub annule_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub annule_motif: Option<String>,
    #[serde(default)]
    pub cibles: Vec<CibleEvenementDto>,
}

/// Événement qui chevauche (avertissement, jamais un refus).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChevauchementDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub effet: String,
}

/// Réponse à la création d'un événement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatEvenementDto {
    pub evenement: EvenementCalendrierDto,
    #[serde(default)]
    pub chevauchements: Vec<ChevauchementDto>,
}

/// Création d'un événement (`POST /structure/calendrier/evenements`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EvenementSaisieDto {
    pub annee_id: Uuid,
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub du_demi: Option<String>,
    pub au_demi: Option<String>,
    /// Absent : effet par défaut du type.
    pub effet: Option<String>,
    pub cibles: Vec<CibleEvenementDto>,
    pub publie_familles: bool,
    pub publie_personnels: bool,
    pub motif: Option<String>,
    /// Rattrapage : jour de la semaine dont la journée suit l'emploi du temps.
    pub jour_reference: Option<String>,
}

/// Corps de `POST /structure/calendrier/evenements/{id}/annuler`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MotifDto {
    pub motif: String,
}

// ───────────────────────── Adoption du calendrier officiel ─────────────────────────

/// Corps de `POST /structure/calendrier/adoption` : sans `apercu = false`, rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AdoptionDto {
    pub annee_id: Uuid,
    pub apercu: bool,
    pub accepter_differences: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneAdoptionDto {
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub origine: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DifferenceAdoptionDto {
    pub evenement_id: Uuid,
    pub libelle: String,
    pub du_actuel: NaiveDate,
    pub au_actuel: NaiveDate,
    pub du_officiel: NaiveDate,
    pub au_officiel: NaiveDate,
    pub version_officielle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PontPossibleDto {
    pub ferie: NaiveDate,
    pub libelle_ferie: String,
    pub pont: NaiveDate,
}

/// Rapport de l'adoption (aperçu ou écriture).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RapportAdoptionDto {
    pub annee_id: Uuid,
    #[serde(default)]
    pub zone: Option<String>,
    /// Des lignes officielles existent pour cette zone et cette année.
    pub officiel_disponible: bool,
    #[serde(default)]
    pub ajoutes: Vec<LigneAdoptionDto>,
    #[serde(default)]
    pub feries_ajoutes: Vec<LigneAdoptionDto>,
    #[serde(default)]
    pub differences: Vec<DifferenceAdoptionDto>,
    #[serde(default)]
    pub differences_acceptees: bool,
    #[serde(default)]
    pub inchanges: usize,
    #[serde(default)]
    pub ponts_possibles: Vec<PontPossibleDto>,
    #[serde(default)]
    pub avertissements: Vec<String>,
    pub ecrit: bool,
}

// ───────────────────────── Fermetures exceptionnelles ─────────────────────────

/// Corps de `POST /structure/fermetures` : `apercu = true` ne fait que calculer ce que la fermeture touche.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FermetureSaisieDto {
    pub apercu: bool,
    pub libelle: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub du_demi: Option<String>,
    pub au_demi: Option<String>,
    /// Absent : tous les services, sauf restauration et internat si des internes sont présents.
    pub services_touches: Option<Vec<String>>,
    pub internes_presents: bool,
    pub cibles: Vec<CibleEvenementDto>,
    pub motif: String,
    pub publie_familles: bool,
    pub publie_personnels: bool,
}

/// Corps de `PUT /structure/fermetures/{id}` : prolongation ou raccourcissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FermetureModifDto {
    pub au: Option<NaiveDate>,
    pub motif: String,
    pub version_attendue: Option<i32>,
}

/// Ce qu'une fermeture touche (aperçu).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuFermetureDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub effet: String,
    #[serde(default)]
    pub services_touches: Vec<String>,
    /// Services qui restent ouverts.
    #[serde(default)]
    pub services_maintenus: Vec<String>,
    /// Jours de cours supprimés par la fermeture.
    #[serde(default)]
    pub jours_cours_touches: Vec<NaiveDate>,
    #[serde(default)]
    pub chevauchements: Vec<ChevauchementDto>,
    /// Socles à prévenir, selon les services touchés.
    #[serde(default)]
    pub socles_a_prevenir: Vec<String>,
    #[serde(default)]
    pub avertissements: Vec<String>,
    /// Ce que le serveur ne sait pas calculer, dit franchement.
    #[serde(default)]
    pub non_calculable: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatFermetureDto {
    pub apercu: ApercuFermetureDto,
    #[serde(default)]
    pub evenement: Option<EvenementCalendrierDto>,
    pub ecrit: bool,
}

/// Corps de `POST /structure/fermetures/{id}/lever`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeverFermetureDto {
    pub motif: String,
    pub a_partir_du: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HistoriqueFermetureDto {
    pub id: Uuid,
    pub changement: String,
    pub origine: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub services_touches: Vec<String>,
    #[serde(default)]
    pub levee_prevue_le: Option<DateTime<Utc>>,
    pub le: DateTime<Utc>,
}

// ───────────────────────── Semaines A/B ─────────────────────────

/// Règle des types de semaine d'une année.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RegleSemaineDto {
    pub etiquettes: Vec<String>,
    /// `alternance_continue` ou `reprise_apres_vacances`.
    pub mode: String,
    /// Lundi de la première semaine, qui porte la première étiquette.
    pub premiere_semaine: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SemaineDto {
    pub lundi: NaiveDate,
    #[serde(default)]
    pub etiquette: Option<String>,
    /// `calcule` ou `force`.
    pub source: String,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SemainesDto {
    #[serde(default)]
    pub regle: Option<RegleSemaineDto>,
    #[serde(default)]
    pub semaines: Vec<SemaineDto>,
}

/// Corps de `PUT /structure/semaines`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegleSemaineSaisieDto {
    pub annee_id: Uuid,
    pub etiquettes: Vec<String>,
    pub mode: String,
    pub premiere_semaine: NaiveDate,
}

/// Corps de `POST /structure/semaines/forcer` (`etiquette` absente : semaine sans étiquette).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ForcerSemaineDto {
    pub annee_id: Uuid,
    pub lundi: NaiveDate,
    pub etiquette: Option<String>,
    pub motif: String,
}

/// Corps de `POST /structure/semaines/liberer`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LibererSemaineDto {
    pub annee_id: Uuid,
    pub lundi: NaiveDate,
}
