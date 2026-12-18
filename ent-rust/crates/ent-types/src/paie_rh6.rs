//! Types JSON du socle 49 (paie), lot RH6b : tableau des échéances du personnel (RHP-199).
//!
//! Aucune règle ici : le serveur décide (droits, calcul, clôture). Une échéance ne porte jamais de donnée de santé (R-RH6) ni de NIR.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une ligne du tableau des échéances (`GET /rh/echeances/tableau`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EcheanceSuiviDto {
    pub id: Uuid,
    /// Absent pour une échéance de l'établissement (DSN mensuelle).
    pub salarie_id: Option<Uuid>,
    /// Matricule interne du salarié (jamais le nom ni le NIR).
    pub matricule: Option<String>,
    pub contrat_id: Option<Uuid>,
    /// `dpae`, `fin_essai`, `fin_cdd`, `visite`, `entretien_parcours`, `bilan_8_ans`, `titre_sejour`, `signalement_dsn`, `dsn_mensuelle`.
    pub nature: String,
    pub le: NaiveDate,
    /// `depassee`, `aujourdhui`, `proche` ou `lointaine`.
    pub niveau: String,
    /// Négatif si l'échéance est dépassée.
    pub jours_restants: i32,
}

/// Corps de `POST /rh/echeances/{id}/faite` (`rh.dossier.gerer`) : une preuve est obligatoire (une note, ou un document).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarquerFaiteBody {
    #[serde(default)]
    pub preuve_note: Option<String>,
    #[serde(default)]
    pub preuve_document_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EcheanceFaiteDto {
    pub id: Uuid,
    pub faite_le: DateTime<Utc>,
}

/// Résultat de `POST /rh/echeances/recalculer` (`rh.dossier.gerer`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecalculEcheancesDto {
    pub creees: i32,
    pub deplacees: i32,
    pub rouvertes: i32,
    pub closes: i32,
}

/// Corps facultatif de `POST /rh/echeances/recalculer` : limite le recalcul à un salarié (recalcul incrémental).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecalculerEcheancesBody {
    #[serde(default)]
    pub salarie_id: Option<Uuid>,
}
