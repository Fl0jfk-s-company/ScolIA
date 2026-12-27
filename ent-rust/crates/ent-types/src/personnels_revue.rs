//! Personnels (socle 6, lot P10) : revue des accès du personnel et tableau de qualité
//! (`docs/socles/06_PERSONNELS.md` §8.12, PRS-100 et PRS-103). Routes `ent-api/src/personnels_revue.rs`.
//! Aucune logique métier.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Constats calculés à l'ouverture d'une revue (codes fermés, vérifiés par la base).
pub const CONSTATS_REVUE: [&str; 6] = [
    "sans_engagement",
    "engagement_termine",
    "sans_passkey",
    "profil_admin",
    "inactif_90_jours",
    "delegation_ouverte",
];

/// Décisions possibles sur une ligne.
pub const DECISIONS_REVUE: [&str; 3] = ["conserve", "ferme", "corrige"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneRevueDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub role: String,
    /// Constats figés à l'ouverture.
    pub constats: Vec<String>,
    /// `conserve`, `ferme`, `corrige` ; `None` tant que la ligne n'est pas décidée.
    pub decision: Option<String>,
    pub decide_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevueAccesDto {
    pub id: Uuid,
    pub ouverte_le: NaiveDate,
    pub close_le: Option<NaiveDate>,
    pub total: i64,
    pub decidees: i64,
    /// Lignes à constat non décidées en premier, puis par nom.
    pub lignes: Vec<LigneRevueDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RevueAccesResumeDto {
    pub id: Uuid,
    pub ouverte_le: NaiveDate,
    pub close_le: Option<NaiveDate>,
    pub total: i64,
    pub decidees: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeciderLigneBody {
    /// `conserve`, `ferme` ou `corrige`.
    pub decision: String,
}

/// Tableau de qualité des personnels (PRS-100) : un décompte par tuile, jamais de nom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QualitePersonnelsDto {
    pub jour: NaiveDate,
    /// Accès ouverts ou suspendus dont tous les engagements sont terminés (doit être 0).
    pub partis_avec_acces_ouvert: i64,
    /// Accès de personnel ouverts sans engagement.
    pub sans_engagement: i64,
    /// Accès de personnel sans passkey enrôlée.
    pub sans_passkey: i64,
    /// Engagements de nature limitée (contractuel, vacataire, stagiaire…) sans date de fin.
    pub engagements_limites_sans_fin: i64,
    /// Délégations accordées depuis plus de 60 jours.
    pub delegations_ouvertes_60_jours: i64,
    /// Invitations envoyées, ni acceptées ni annulées.
    #[serde(default)]
    pub invitations_en_attente: i64,
    /// Services ouverts de l'année courante sans titulaire ni suppléant ce jour.
    #[serde(default)]
    pub services_vacants: i64,
    /// Classes de l'année courante sans professeur principal ce jour.
    #[serde(default)]
    pub classes_sans_pp: i64,
    /// Créneaux de l'emploi du temps qui ne disent pas quel service ils servent.
    #[serde(default)]
    pub creneaux_sans_service: i64,
    /// Qualifications expirées, non renouvelées, de personnes encore en poste.
    #[serde(default)]
    pub qualifications_expirees: i64,
    /// Intervenants, vacataires, bénévoles et stagiaires présents sans référent.
    #[serde(default)]
    pub intervenants_sans_referent: i64,
}
