//! Paiements (socle 25, lot P7) : remboursements et crédits (`docs/socles/25_PAIEMENTS.md` §11 ; CF-69). Routes
//! `ent-api/src/paiements_remboursements.rs`. L'IBAN n'est jamais rendu en clair : seul le masque l'est.
//! Les corps du lot sortant (validation, remise, annulation, fichier) sont ceux du lot de paiement du socle 48
//! (`comptabilite_achats`) : même moteur de double validation.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/remboursements/credit` : la comptabilité constate un crédit qui n'a pas de pièce source (excédent de
/// bourse ou de voyage, caution, départ). La justification est obligatoire.
#[derive(Clone, Debug, Deserialize)]
pub struct ProposerCreditBody {
    pub foyer_id: Uuid,
    /// `excedent_bourse`, `excedent_voyage`, `caution`, `depart`.
    pub motif_credit: String,
    pub montant_centimes: i64,
    pub justification: String,
}

/// `POST /paiements/remboursements/{id}/choix` : le **payeur** choisit comment retrouver son crédit.
#[derive(Clone, Debug, Deserialize)]
pub struct ChoisirRemboursementBody {
    /// `virement`, `cheque` ou `imputation`.
    pub mode: String,
    /// Virement : `mandat` (IBAN du mandat actif) ou `saisi` (IBAN saisi, contrôlé modulo 97 et signé par passkey).
    #[serde(default)]
    pub iban_origine: Option<String>,
    #[serde(default)]
    pub iban: Option<String>,
    #[serde(default)]
    pub bic: Option<String>,
    #[serde(default)]
    pub titulaire: Option<String>,
    /// Imputation : pièce à venir **du même foyer**.
    #[serde(default)]
    pub facture_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemboursementDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    /// `reglement`, `avoir`, `manuel`.
    pub source: String,
    pub motif_credit: String,
    pub justification: Option<String>,
    pub montant_centimes: i64,
    /// `propose`, `accepte`, `en_lot`, `verse`, `impute`, `annule`, `refuse`.
    pub etat: String,
    pub mode: Option<String>,
    pub iban_origine: Option<String>,
    pub iban_masque: Option<String>,
    pub titulaire: Option<String>,
    /// Un IBAN saisi attend la signature du payeur.
    pub signature_attendue: bool,
    pub facture_cible_numero: Option<String>,
    pub lot_numero: Option<String>,
    pub reference_versement: Option<String>,
    /// Crédit sans réponse du payeur depuis plus de 90 jours, ou crédit d'un départ : à relancer, jamais perdu.
    pub dormant: bool,
    pub propose_le: DateTime<Utc>,
    pub etat_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BalayageRemboursementsDto {
    pub propositions: i64,
    pub dormants: i64,
}

/// `POST /paiements/remboursements/lots` : regroupe des remboursements acceptés par virement.
#[derive(Clone, Debug, Deserialize)]
pub struct PreparerLotRemboursementBody {
    pub remboursement_ids: Vec<Uuid>,
    pub date_execution: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LotRemboursementDto {
    pub id: Uuid,
    pub numero: String,
    /// `brouillon`, `a_valider`, `valide`, `genere`, `remis`, `annule`.
    pub etat: String,
    pub date_execution: NaiveDate,
    pub total_centimes: i64,
    pub nb_paiements: i32,
    pub double_validation: bool,
    pub prepare_par_user_id: Uuid,
    pub valide_1_par_user_id: Option<Uuid>,
    pub valide_2_par_user_id: Option<Uuid>,
    pub fichier_sha256: Option<String>,
    pub reference_remise: Option<String>,
    pub annule_motif: Option<String>,
    pub remboursements: Vec<RemboursementDto>,
}
