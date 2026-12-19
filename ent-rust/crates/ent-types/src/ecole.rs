//! Socle 50 (premier degré) : contrat des routes `/ecoles/*`. Types partagés par `ent-api` et le frontend ;
//! aucune logique métier.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Jours de classe d'une école.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoursEcoleDto {
    pub lun: bool,
    pub mar: bool,
    pub mer: bool,
    pub jeu: bool,
    pub ven: bool,
    pub sam: bool,
    pub dim: bool,
}

/// Profil d'une école (`GET /ecoles`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoleProfilDto {
    pub id: Uuid,
    pub site_id: Uuid,
    /// `maternelle`, `elementaire` ou `primaire`.
    pub type_ecole: String,
    pub uai_ecole: Option<String>,
    pub directeur_user_id: Option<Uuid>,
    pub jours: JoursEcoleDto,
    pub seuil_signalement: i16,
    /// `civil` ou `glissant`.
    pub mois_signalement: String,
}

/// Une ligne de l'appel d'une demi-journée (`GET /ecoles/appels/{id}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAppelEcoleDto {
    pub eleve_id: Uuid,
    /// `present`, `absent` ou `retard`.
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    /// Motif codé (`inconnu` par défaut).
    pub motif: String,
}

/// Appel d'une classe pour une demi-journée : lignes saisies et élèves attendus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelEcoleDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    /// `matin` ou `apres_midi`.
    pub demi_journee: String,
    pub cloture: bool,
    pub lignes: Vec<LigneAppelEcoleDto>,
    pub attendus: Vec<Uuid>,
}

/// Ligne envoyée à `POST /ecoles/appels/{id}/lignes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAppelEcoleSaisieDto {
    pub eleve_id: Uuid,
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: Option<String>,
}
