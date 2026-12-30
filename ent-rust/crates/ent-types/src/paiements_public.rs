//! Paiements (socle 25, lot P14) : établissement public (EPLE). Régie, transmission à l'agent comptable, organismes payeurs
//! (`docs/socles/25_PAIEMENTS.md` PAY-222, PAY-233 à PAY-235, R-P31, R-P33). Routes `ent-api/src/paiements_public.rs`.
//! Aucun IBAN. Les montants sont en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/public/regie/nomination` : nommer le régisseur, avec l'agrément de l'agent comptable (l'acteur).
#[derive(Clone, Debug, Deserialize)]
pub struct NommerRegisseurBody {
    pub regisseur_id: Uuid,
    pub plafond_encaisse_centimes: i64,
}

/// `POST /paiements/public/regie/versements` : verser l'encaisse au comptable (le régisseur seul).
#[derive(Clone, Debug, Deserialize)]
pub struct VerserRegieBody {
    pub montant_centimes: i64,
    pub bordereau: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NominationDto {
    pub id: Uuid,
    pub regisseur_id: Uuid,
    pub agrement_par: Uuid,
    pub agrement_le: NaiveDate,
    pub plafond_encaisse_centimes: i64,
    pub debut: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersementRegieDto {
    pub numero: i64,
    pub montant_centimes: i64,
    pub verse_le: NaiveDate,
    pub bordereau: String,
}

/// `GET /paiements/public/regie`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegieDto {
    pub nomination: Option<NominationDto>,
    /// Encaissements en espèces et en chèques depuis le début de la nomination, moins les versements et les annulations.
    pub encaisse_centimes: i64,
    pub plafond_depasse: bool,
    pub versements: Vec<VersementRegieDto>,
}

/// `POST /paiements/public/transmissions` : proposer la transmission d'un impayé à l'agent comptable.
#[derive(Clone, Debug, Deserialize)]
pub struct ProposerTransmissionBody {
    pub foyer_id: Uuid,
}

/// `POST /paiements/public/transmissions/{id}/decision` : l'ordonnateur autorise la poursuite ou propose la non-valeur.
#[derive(Clone, Debug, Deserialize)]
pub struct DecisionTransmissionBody {
    /// `autoriser` ou `non_valeur`.
    pub decision: String,
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransmissionDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub montant_centimes: i64,
    pub nb_pieces: i32,
    /// `proposee`, `autorisee` (transmise à l'agent comptable) ou `non_valeur_proposee` (à soumettre au conseil d'administration).
    pub statut: String,
    pub proposee_le: DateTime<Utc>,
    pub decision_motif: Option<String>,
}

/// `POST /paiements/public/organismes` : enregistrer une somme attendue d'un organisme payeur.
#[derive(Clone, Debug, Deserialize)]
pub struct AttendreOrganismeBody {
    pub organisme: String,
    pub objet: String,
    pub montant_centimes: i64,
    pub mandatement_attendu_le: NaiveDate,
    /// Facture que l'organisme règle : la famille n'est pas relancée sur ce montant tant qu'il n'est pas reçu (R-P31).
    #[serde(default)]
    pub facture_numero: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrganismeAttenteDto {
    pub id: Uuid,
    pub numero: i64,
    pub organisme: String,
    pub objet: String,
    pub montant_centimes: i64,
    pub mandatement_attendu_le: NaiveDate,
    pub recu_le: Option<NaiveDate>,
    #[serde(default)]
    pub facture_numero: Option<String>,
    /// R-P31 : vrai seulement une fois le délai passé sans réception ; la relance va alors à l'organisme, jamais à la famille.
    pub relance_organisme_possible: bool,
}
