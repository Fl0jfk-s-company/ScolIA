//! Socle 50 (premier degré) : contrat des routes `/ecoles/*`. Types partagés par `ent-api` et le frontend ;
//! aucune logique métier.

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
