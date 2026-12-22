//! Paiements (socle 25, lot P7b) : IBAN de remboursement **saisi** par le payeur et signé par passkey, lot de virements
//! sortants (pain.001) à double validation. Routes `ent-api/src/paiements_virements.rs`. L'IBAN n'est jamais rendu en clair :
//! seul le masque l'est. Les corps de validation, de remise et d'annulation du lot sont ceux du lot de paiement du socle 48.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::paiements_recouvrement::RemboursementDto;

/// `POST /paiements/mes-ibans` : le payeur déclare le compte sur lequel il veut être remboursé.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DeclarerIbanBody {
    pub foyer_id: Uuid,
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    pub titulaire: String,
}

/// `POST /paiements/mes-credits/{id}/remboursement-iban` : demande de virement sur un IBAN saisi **et signé**.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DemanderRemboursementIbanBody {
    pub iban_saisi_id: Uuid,
    /// Tout le reste du crédit par défaut.
    #[serde(default)]
    pub montant_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IbanSaisiDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    /// IBAN **masqué**.
    pub iban_masque: String,
    pub titulaire: String,
    /// Signé par passkey : seul un IBAN signé sert à un virement.
    pub signe: bool,
    pub signe_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

/// Défi de signature par passkey : options WebAuthn (JSON opaque), texte présenté et son empreinte.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DefiSignatureDto {
    pub defi_id: Uuid,
    pub options: serde_json::Value,
    pub texte: String,
    pub texte_sha256: String,
    pub intention: String,
}

/// `POST …/signature` : assertion WebAuthn issue du défi.
#[derive(Clone, Debug, Deserialize)]
pub struct SignerBody {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

/// `POST /paiements/lots-remboursement` : regroupe des remboursements **validés par virement**.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PreparerLotRemboursementBody {
    pub remboursement_ids: Vec<Uuid>,
    pub date_execution: NaiveDate,
}

/// `POST …/annulation` : le motif est obligatoire ; si le fichier du lot a été produit, `fichier_non_depose` doit être
/// explicitement `true` (le fichier n'a jamais été remis à la banque : sinon la famille serait payée deux fois).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerLotRemboursementsBody {
    pub motif: Option<String>,
    #[serde(default)]
    pub fichier_non_depose: Option<bool>,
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
