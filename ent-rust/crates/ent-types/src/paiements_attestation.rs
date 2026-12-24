//! Paiements (socle 25, lot P10) : attestations de paiement, de frais de garde, de situation de compte (quitus) et relevé
//! (`docs/socles/25_PAIEMENTS.md` §8 ; PAY-180 à PAY-182, PAY-220). Routes `ent-api/src/paiements_attestation.rs`.
//! Une attestation ne porte **que des montants** (élève, catégorie, jour). Aucune logique métier.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/attestations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestationDemande {
    /// Obligatoire pour le guichet ; un payeur qui n'a qu'un compte peut l'omettre.
    #[serde(default)]
    pub foyer_id: Option<Uuid>,
    /// `paiement`, `frais_garde`, `quitus` ou `releve`.
    pub type_attestation: String,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    /// Début de période (sans objet pour un quitus).
    #[serde(default)]
    pub debut: Option<NaiveDate>,
    /// Fin de période, ou date de situation d'un quitus (aujourd'hui par défaut).
    #[serde(default)]
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAttestationDto {
    pub rang: i16,
    pub eleve_id: Option<Uuid>,
    pub eleve_libelle: Option<String>,
    pub categorie: String,
    pub jour: Option<NaiveDate>,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestationDto {
    pub id: Uuid,
    pub numero: String,
    pub foyer_id: Uuid,
    pub type_attestation: String,
    pub eleve_id: Option<Uuid>,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
    pub total_centimes: i64,
    pub empreinte: String,
    pub delivre_le: DateTime<Utc>,
    pub lignes: Vec<LigneAttestationDto>,
    /// L'empreinte recalculée est celle qui a été scellée.
    pub conforme: bool,
}
