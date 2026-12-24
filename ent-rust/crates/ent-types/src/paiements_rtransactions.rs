//! Paiements (socle 25, lot P4) : R-transactions SEPA (reject, return, refund, reversal, revocation), enquête de remboursement,
//! re-présentation (`docs/socles/25_PAIEMENTS.md` §7.5). Routes `ent-api/src/paiements_rtransactions.rs`. Aucune logique métier ;
//! aucun IBAN, jamais.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/rtransactions` : enregistrer l'avis de la banque (reject, return, refund) ou le geste de
/// l'établissement (reversal, revocation).
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct EnregistrerRtransactionBody {
    /// `reject`, `return`, `refund`, `reversal`, `revocation`.
    pub type_rtransaction: String,
    pub prelevement_id: Uuid,
    /// Code ISO 20022 du référentiel versionné (AM04, MD06, DUPL…).
    pub code: String,
    /// Date de l'avis de la banque (aujourd'hui par défaut ; jamais dans le futur).
    #[serde(default)]
    pub recue_le: Option<NaiveDate>,
    /// Obligatoire pour `reversal` et `revocation` (geste de l'établissement).
    #[serde(default)]
    pub motif: Option<String>,
}

/// `POST /paiements/rtransactions/revocation-lot` : révoquer avant règlement toutes les lignes en cours d'un lot remis.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RevoquerLotBody {
    pub lot_id: Uuid,
    pub motif: String,
    #[serde(default)]
    pub code: Option<String>,
}

/// `POST /paiements/rtransactions/{id}/representation` : annoncer à nouveau l'échéance rouverte (pré-notification spécifique).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RepresentationBody {
    /// Jour de prélèvement souhaité (ramené au jour ouvré suivant) ; au moins le délai de pré-notification après aujourd'hui.
    pub date: NaiveDate,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConclureEnqueteBody {
    /// `true` : la réclamation est fondée (mandat révoqué) ; `false` : non fondée (mandat réactivé, preuve jointe obligatoire).
    pub fondee: bool,
    pub conclusion: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnqueteDto {
    pub id: Uuid,
    /// `ouverte`, `preuve_jointe`, `close_fondee`, `close_non_fondee`.
    pub statut: String,
    pub ouverte_le: DateTime<Utc>,
    pub preuve_mode: Option<String>,
    pub preuve_signe_le: Option<DateTime<Utc>>,
    pub preuve_texte_sha256: Option<String>,
    pub preuve_canal: Option<String>,
    pub conclusion: Option<String>,
    pub close_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RtransactionDto {
    pub id: Uuid,
    pub numero: i64,
    /// `reject`, `return`, `refund`, `reversal`, `revocation`.
    pub type_rtransaction: String,
    pub prelevement_id: Uuid,
    pub lot_id: Option<Uuid>,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_id: Uuid,
    pub echeance_id: Option<Uuid>,
    pub montant_centimes: i64,
    pub date_reglement: NaiveDate,
    pub recue_le: NaiveDate,
    pub delai_ouvres: Option<i32>,
    /// Remboursement : `8_semaines` ou `13_mois`.
    pub fenetre: Option<String>,
    pub code_motif: String,
    pub libelle_motif: String,
    pub referentiel_version: String,
    pub definitif: bool,
    pub cause_etablissement: bool,
    pub motif_saisie: Option<String>,
    pub frais_centimes: i64,
    /// `representation`, `paiement_manuel`, `echeance_rouverte`.
    pub suite: String,
    pub raison_manuel: Option<String>,
    pub mandat_suspendu: bool,
    pub encaissement_contrepasse: bool,
    pub quittance_annulee: bool,
    pub pause_relances_jusqu: Option<NaiveDate>,
    pub explication: String,
    pub saisi_le: DateTime<Utc>,
    pub enquete: Option<EnqueteDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RapportRevocationLotDto {
    pub revoquees: Vec<RtransactionDto>,
    /// Lignes laissées en l'état (règlement trop proche ou passé), avec la raison.
    pub laissees: Vec<String>,
    pub lot_annule: bool,
}

/// Ce que la famille voit d'un incident de prélèvement : pourquoi, et ce qui se passe maintenant. Ni IBAN ni motif interne.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IncidentFamilleDto {
    pub id: Uuid,
    pub numero: i64,
    pub type_rtransaction: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub montant_centimes: i64,
    pub date_reglement: NaiveDate,
    pub libelle_motif: String,
    pub explication: String,
    pub suite: String,
    pub mandat_suspendu: bool,
    pub saisi_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotifReferentielDto {
    pub code: String,
    pub libelle: String,
    pub definitif: bool,
    pub cause_etablissement: bool,
    /// Types où le motif s'applique.
    pub types: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferentielMotifsDto {
    pub version: String,
    pub motifs: Vec<MotifReferentielDto>,
}
