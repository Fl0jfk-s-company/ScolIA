//! Paiements (socle 25, lot P13) : procédures de surendettement (`docs/socles/25_PAIEMENTS.md` PAY-213 à PAY-215, R-P25).
//! Routes `ent-api/src/paiements_surendettement.rs`. Aucun IBAN ; le dossier de la commission (pièce) reste au socle 7.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/surendettement` (PAY-213) : déclarer une procédure à la date de recevabilité.
#[derive(Clone, Debug, Deserialize)]
pub struct DeclarerSurendettementBody {
    pub foyer_id: Uuid,
    pub commission: String,
    pub date_recevabilite: NaiveDate,
    /// Date de publication au BODACC, si elle est déjà connue (elle peut être posée plus tard, une fois).
    #[serde(default)]
    pub date_bodacc: Option<NaiveDate>,
}

/// `POST /paiements/surendettement/{id}/bodacc` : poser la date de publication au BODACC (une fois).
#[derive(Clone, Debug, Deserialize)]
pub struct PoserBodaccBody {
    pub date_bodacc: NaiveDate,
}

/// `POST /paiements/surendettement/{id}/decision` (PAY-215) : `plan`, `mesures`, `efface` ou `retabli`.
#[derive(Clone, Debug, Deserialize)]
pub struct DecisionSurendettementBody {
    pub decision: String,
    pub motif: String,
    /// Montant perdu, obligatoire pour `efface` (perte sans reprise).
    #[serde(default)]
    pub perte_centimes: Option<i64>,
    /// Échéancier fixé par la commission : obligatoire pour `plan`, facultatif pour `mesures`.
    #[serde(default)]
    pub echeancier: Option<EcheancierCommissionBody>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EcheancierCommissionBody {
    pub nb_echeances: i32,
    pub premiere_echeance: NaiveDate,
    /// Total à rembourser, au plus ce qui reste dû à la recevabilité ; absent : ce reste en entier.
    #[serde(default)]
    pub montant_centimes: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SurendettementDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub commission: String,
    pub date_recevabilite: NaiveDate,
    pub date_bodacc: Option<NaiveDate>,
    /// `ouvert`, `plan`, `mesures`, `efface` ou `retabli`.
    pub statut: String,
    /// État de créance figé à la déclaration : ce qui restait dû sur les échéances antérieures ou égales à la recevabilité.
    pub creance_centimes: i64,
    pub nb_pieces: i32,
    pub perte_centimes: Option<i64>,
    /// Numéro du plan de paiement en cours fixé par la commission.
    #[serde(default)]
    pub plan_numero: Option<i64>,
    pub decision_motif: Option<String>,
    pub ouvert_le: DateTime<Utc>,
    pub decision_le: Option<DateTime<Utc>>,
    /// Date limite de déclaration de la créance (recevabilité + 30 jours) tant que la procédure est ouverte.
    pub limite_declaration_creance: Option<NaiveDate>,
    /// Date limite après publication au BODACC (+ 2 mois) tant que la procédure est en cours.
    pub limite_bodacc: Option<NaiveDate>,
}
