//! Socle 43, PS1, PS7 et PS8 : entités organisatrices, règles d'une activité (critères d'accès, payeur, accord des
//! titulaires), attribution par tirage, reconduction. Aucune logique métier.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize)]
pub struct CreerOrganisateurBody {
    pub code: String,
    pub libelle: String,
    /// `etablissement`, `association`, `ogec`, `collectivite`, `prestataire`.
    pub nature: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganisateurDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub actif: bool,
}

/// Critère d'accès : `niveau`, `classe`, `groupe` (par `reference_id`) ; `regime`, `age_min`, `age_max` (par `valeur`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CritereDto {
    pub nature: String,
    #[serde(default)]
    pub reference_id: Option<Uuid>,
    #[serde(default)]
    pub valeur: Option<String>,
}

/// `PUT /periscolaire/activites/{id}/regles` : remplace l'ensemble des règles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglesActiviteBody {
    #[serde(default)]
    pub organisateur_id: Option<Uuid>,
    /// `famille`, `etablissement` ou `organisateur`.
    pub payeur: String,
    /// Objet et usage d'accord du socle 18 (les deux ou aucun).
    #[serde(default)]
    pub accord_objet_code: Option<String>,
    #[serde(default)]
    pub accord_usage_code: Option<String>,
    /// `arrivee`, `tirage`, ou absent : réglage de l'établissement.
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub criteres: Vec<CritereDto>,
    /// Capacité de sécurité : élèves par encadrant (absent : pas de limite).
    #[serde(default)]
    pub eleves_par_encadrant: Option<i16>,
    /// `acm` ou `acm_pedt` : accueil collectif de mineurs, taux de CASF R227-16.
    #[serde(default)]
    pub accueil_mineurs: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglesActiviteDto {
    pub activite_id: Uuid,
    pub regles: ReglesActiviteBody,
    /// Mode réellement appliqué (`arrivee` ou `tirage`).
    pub attribution_effective: String,
    /// Le tirage a été fait.
    pub attribuee: bool,
}

/// `GET` / `PUT /periscolaire/reglage`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglagePeriscolaireDto {
    pub attribution: String,
    /// `reconduit`, `sans_autre_activite`, dans l'ordre de poids.
    pub priorites: Vec<String>,
}

/// `POST /periscolaire/activites/{id}/attribution`.
#[derive(Clone, Debug, Deserialize)]
pub struct AttributionBody {
    pub apercu: bool,
    /// Graine rendue par l'aperçu, à renvoyer pour confirmer. Elle se calcule des demandes et ne se choisit pas.
    #[serde(default)]
    pub graine: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RangTirageDto {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
    pub rang: i32,
    pub groupe_priorite: i16,
    pub retenu: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttributionDto {
    pub activite_id: Uuid,
    pub graine: i64,
    pub priorites: Vec<String>,
    pub applique: bool,
    /// Le rejeu (mêmes candidats, même graine) redonne le même ordre.
    pub rejeu_conforme: bool,
    pub rangs: Vec<RangTirageDto>,
}

/// `POST /periscolaire/reconduction` : aperçu (`apercu = true`, rien n'est écrit) puis confirmation.
#[derive(Clone, Debug, Deserialize)]
pub struct ReconduireBody {
    pub activite_ids: Vec<Uuid>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub avec_inscriptions: bool,
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconductionActiviteDto {
    pub source_id: Uuid,
    pub libelle: String,
    pub code: String,
    /// Absent à l'aperçu ou si refusée.
    pub nouvelle_id: Option<Uuid>,
    /// `annulee`, `deja_reconduite`, `code_pris`, `introuvable`.
    pub refus: Option<String>,
    /// Inscriptions reprises, à autoriser de nouveau.
    pub reprises: i32,
    /// Élèves non repris (sortis ou ne répondant plus aux critères).
    pub ecartes: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatReconductionDto {
    pub applique: bool,
    pub activites: Vec<ReconductionActiviteDto>,
}
