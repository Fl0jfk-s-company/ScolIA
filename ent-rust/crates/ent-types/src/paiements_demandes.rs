//! Report d'échéance et prévenance demandés par la famille (socle 25, PAY-216 et PAY-217).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemandeDto {
    pub id: Uuid,
    pub foyer: String,
    pub facture_numero: String,
    pub echeance_libelle: String,
    pub echeance_date: NaiveDate,
    pub montant_centimes: i64,
    /// `report` ou `prevenance`.
    pub nature: String,
    pub date_souhaitee: Option<NaiveDate>,
    /// Date fixée par la comptabilité.
    pub date_retenue: Option<NaiveDate>,
    pub message: String,
    /// `en_attente`, `acceptee`, `refusee` ou `levee`.
    pub statut: String,
    pub cree_le: DateTime<Utc>,
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcheanceAVenirDto {
    pub echeance_id: Uuid,
    pub facture_numero: String,
    pub libelle: String,
    pub date_echeance: NaiveDate,
    pub reste_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MesDemandesDto {
    pub echeances: Vec<EcheanceAVenirDto>,
    pub demandes: Vec<DemandeDto>,
    /// Reports encore possibles cette année scolaire.
    pub reports_restants: i64,
    pub report_jours_max: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DemanderBody {
    pub echeance_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub date_souhaitee: Option<NaiveDate>,
    #[serde(default)]
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeciderBody {
    pub accepter: bool,
    #[serde(default)]
    pub reponse: String,
    /// En acceptant : la date à laquelle l'échéance repartira.
    #[serde(default)]
    pub date_retenue: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeverBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglageDemandesDto {
    pub reports_par_an: i16,
    pub report_jours_max: i16,
}
