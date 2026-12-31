//! Paiements (socle 25, lot P13) : recours contre un co-signataire solidaire (PAY-212) et décès d'un co-signataire (CF-98).
//! Routes `ent-api/src/paiements_recours.rs`. L'avis au co-signataire ne contient que le montant et la période.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une proposition possible, calculée : rien n'est écrit tant qu'une personne ne la propose pas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoursCandidatDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub annee_scolaire: String,
    pub personne_id: Uuid,
    pub cosignataire: String,
    pub montant_centimes: i64,
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoursDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub eleve: String,
    pub annee_scolaire: String,
    pub cosignataire: String,
    pub montant_centimes: i64,
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
    /// `propose`, `decide`, `refuse`, `avise` ou `annule`.
    pub statut: String,
    pub propose_le: DateTime<Utc>,
    pub decide_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    pub avise_le: Option<DateTime<Utc>>,
    pub avis_reference: Option<String>,
    pub annule_motif: Option<String>,
    /// Texte de l'avis à remettre par une personne (seulement une fois le recours décidé) : montant et période, rien d'autre.
    pub avis: Option<String>,
}

/// Un signataire d'un contrat à clause solidaire.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CosignataireDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub deces_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoursEtatDto {
    /// Réglage « paiements.recours_cosignataire » : désactivé par défaut.
    pub actif: bool,
    pub candidats: Vec<RecoursCandidatDto>,
    pub recours: Vec<RecoursDto>,
    pub cosignataires: Vec<CosignataireDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProposerRecoursBody {
    pub foyer_id: Uuid,
    pub eleve_id: Uuid,
    pub annee_scolaire: String,
    pub personne_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeciderRecoursBody {
    pub accepter: bool,
    pub motif: String,
}

/// Constat de la remise de l'avis, faite par une personne (aucun envoi automatique).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AviserRecoursBody {
    /// `lrar`, `simple` ou `remise_en_main`.
    pub mode: String,
    pub reference: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnnulerRecoursBody {
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecesCosignataireBody {
    pub personne_id: Uuid,
    pub date_deces: NaiveDate,
}
