//! Personnels (socle 6, lot P16a) : renouvellement d'un engagement en un geste (PRS-121, R-P9).
//! Routes `ent-api/src/personnels_renouvellement.rs`. Aucune logique métier.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::personnels::EngagementDto;

/// `POST /personnels/engagements/{id}/renouvellement`. Avec `apercu`, rien n'est écrit.
#[derive(Clone, Debug, Deserialize)]
pub struct RenouvelerEngagementBody {
    /// Nouvelle date de fin (strictement après l'ancienne).
    pub au: NaiveDate,
    #[serde(default)]
    pub apercu: bool,
}

/// Ce qui prend fin avec l'engagement, à la même date, et reste à décider élément par élément.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ARenouvelerDto {
    pub interventions: i64,
    pub missions: i64,
    pub responsabilites_groupes: i64,
    pub equipes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenouvellementDto {
    /// L'engagement (avant l'écriture en aperçu, après sinon).
    pub engagement: EngagementDto,
    pub au_avant: NaiveDate,
    pub au: NaiveDate,
    pub applique: bool,
    /// État de l'accès avant l'opération : `ouvert`, `suspendu`, `ferme` ou `sans_compte`.
    pub acces_avant: String,
    /// L'accès était fermé depuis 30 jours au plus : il est rouvert sans nouvelle invitation (R-P9).
    pub acces_rouvert: bool,
    pub a_renouveler: ARenouvelerDto,
}
