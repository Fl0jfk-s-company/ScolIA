//! Paiements (socle 25, lot P2) : mandats SEPA électroniques et papier (`docs/socles/25_PAIEMENTS.md` §7.2, §15.2 ;
//! PAY-111 à PAY-126). Routes `ent-api/src/paiements_mandats.rs`. Aucune logique métier ; aucun IBAN complet n'est
//! jamais rendu : seul le masque l'est.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/mandats` : le **payeur** demande un mandat (la RUM est attribuée par le serveur).
#[derive(Clone, Debug, Deserialize)]
pub struct CreerMandatBody {
    pub foyer_id: Uuid,
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    /// Nom du titulaire du compte.
    pub titulaire: String,
    /// Titulaire différent du payeur (compte joint, grand-parent) : c'est lui qui signe, avec son propre compte.
    #[serde(default)]
    pub titulaire_user_id: Option<Uuid>,
}

/// `POST /paiements/mandats/{id}/avenant` : nouvelle version (nouvel IBAN, nouveau titulaire), même RUM.
#[derive(Clone, Debug, Deserialize)]
pub struct AvenantBody {
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    pub titulaire: String,
    #[serde(default)]
    pub titulaire_user_id: Option<Uuid>,
}

/// `POST /paiements/mandats/papier` : la comptabilité saisit un mandat signé sur papier ; le **scan est obligatoire**
/// (pièce du coffre de documents).
#[derive(Clone, Debug, Deserialize)]
pub struct SaisirMandatPapierBody {
    pub foyer_id: Uuid,
    /// Payeur concerné (compte utilisateur lié au foyer avec la charge du paiement).
    pub payeur_user_id: Uuid,
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    pub titulaire: String,
    pub scan_document_id: Uuid,
}

/// `GET /paiements/mandats/payeurs?foyer_id=` : un payeur du foyer, pour la saisie d'un mandat papier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayeurFoyerDto {
    pub user_id: Uuid,
    pub nom: String,
}

/// `POST /paiements/mandats/scan` : dépôt au coffre du mandat signé sur papier (PDF ou image).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanMandatBody {
    pub foyer_id: Uuid,
    pub nom: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanMandatDto {
    pub document_id: Uuid,
}

/// Motif obligatoire d'une suspension ou d'une révocation par l'établissement.
#[derive(Clone, Debug, Deserialize)]
pub struct MotifBody {
    pub motif: String,
}

/// Défi de signature par passkey : options WebAuthn (JSON opaque), texte présenté et son empreinte.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DefiMandatDto {
    pub defi_id: Uuid,
    pub options: serde_json::Value,
    /// Texte exact de l'autorisation, que la personne lit avant de signer.
    pub texte: String,
    pub texte_sha256: String,
    pub intention: String,
}

/// `POST /paiements/mandats/{id}/signature` : assertion WebAuthn issue du défi.
#[derive(Clone, Debug, Deserialize)]
pub struct SignerMandatBody {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MandatDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub rum: String,
    /// `en_attente_signature`, `en_attente_controle`, `actif`, `suspendu`, `revoke`, `caduc`, `remplace`.
    pub statut: String,
    /// `historique` (avant le lot P2 : preuve non conservée), `electronique` ou `papier`.
    pub origine: String,
    pub version: i32,
    pub iban_masque: String,
    pub titulaire: String,
    pub payeur_user_id: Option<Uuid>,
    pub signataire_user_id: Option<Uuid>,
    /// Une version (avenant) attend la signature.
    pub avenant_en_attente: bool,
    /// Vrai si le mandat ne peut plus servir : payeur sorti du foyer, ou statut autre qu'actif.
    pub ne_sert_plus: bool,
    pub a_resigner: bool,
    pub preuve_disponible: bool,
    pub motif: Option<String>,
    pub entite_facturation_id: Option<Uuid>,
    pub derniere_collecte_le: Option<NaiveDate>,
    pub caduc_avis_le: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

/// Preuve de signature téléchargeable et **vérifiable** : le texte est recalculé et comparé à l'empreinte conservée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreuveMandatDto {
    pub mandat_id: Uuid,
    pub rum: String,
    pub version: i32,
    pub mode: String,
    pub signataire_user_id: Uuid,
    pub texte_version: String,
    pub texte_sha256: String,
    /// Le texte recalculé aujourd'hui (même RUM, même IBAN, même créancier) a bien cette empreinte.
    pub texte_verifie: bool,
    pub canal: String,
    pub signe_le: DateTime<Utc>,
    pub credential_id: Option<String>,
    pub lien_sha256: Option<String>,
}

/// Résultat de la passe de caducité (36 mois sans collecte, avis préalable de 30 jours).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaducitesDto {
    pub avis_envoyes: i64,
    pub rendus_caducs: i64,
}
