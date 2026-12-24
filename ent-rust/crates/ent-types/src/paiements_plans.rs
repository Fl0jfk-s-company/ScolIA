//! Paiements (socle 25, lots P6b et P6c) : plans d'apurement signés, dossiers de recouvrement (mise en demeure, médiation,
//! injonction) et tableau des impayés (`docs/socles/25_PAIEMENTS.md` §9). Routes `ent-api/src/paiements_plans.rs`.
//! Aucune logique métier ; aucun IBAN.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/plans` : la comptabilité propose un plan sur le dû actuel du foyer.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ProposerPlanBody {
    pub foyer_id: Uuid,
    /// Nombre de mensualités (2 à 36).
    pub nb_echeances: i32,
    /// Date de la première mensualité.
    pub premiere_echeance: NaiveDate,
}

/// `POST /paiements/mes-plans/demande` : le payeur demande un plan pour son foyer.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DemanderPlanBody {
    pub foyer_id: Uuid,
    pub nb_echeances: i32,
    pub premiere_echeance: NaiveDate,
}

/// `POST /paiements/mes-plans/{id}/signature` : le payeur accepte le texte exact qu'il a lu (empreinte).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SignerPlanBody {
    pub texte_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MotifBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcheancePlanDto {
    pub rang: i32,
    pub date_echeance: NaiveDate,
    pub montant_centimes: i64,
    pub manquee_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    /// `comptabilite` ou `famille`.
    pub origine: String,
    /// `demande`, `propose`, `actif`, `revocation_proposee`, `termine`, `revoque`, `refuse`.
    pub statut: String,
    pub total_centimes: i64,
    pub nb_echeances: i32,
    pub texte: String,
    pub texte_sha256: String,
    pub cree_le: DateTime<Utc>,
    pub signe_le: Option<DateTime<Utc>>,
    pub motif_cloture: Option<String>,
    pub echeances: Vec<EcheancePlanDto>,
}

/// Rapport d'une évaluation des plans actifs : rien n'est révoqué, on propose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapportEvaluationPlansDto {
    pub echeances_manquees: Vec<Uuid>,
    pub revocations_proposees: Vec<Uuid>,
    pub termines: Vec<Uuid>,
}

// ── P6c ─────────────────────────────────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/dossiers` : préparer un dossier (jamais envoyé ni déposé seul).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PreparerDossierBody {
    pub foyer_id: Uuid,
    /// `mise_en_demeure`, `mediation`, `injonction`.
    pub nature: String,
    #[serde(default)]
    pub pieces: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// `POST /paiements/dossiers/{id}/envoi` : constater l'envoi du courrier ou le dépôt au greffe, fait par une personne.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EnvoyerDossierBody {
    /// `lrar`, `simple` (mise en demeure, médiation) ou `greffe` (injonction).
    pub mode: String,
    pub reference: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CloreDossierBody {
    /// `regularise`, `plan`, `abandonne`, `judiciaire`.
    pub issue: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DossierDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub nature: String,
    /// `prepare`, `decide`, `envoye`, `depose`, `clos`.
    pub statut: String,
    pub montant_du_centimes: i64,
    pub pieces: Option<String>,
    pub note: Option<String>,
    pub prepare_le: DateTime<Utc>,
    pub decide_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    pub mode_envoi: Option<String>,
    pub reference_envoi: Option<String>,
    pub envoye_le: Option<DateTime<Utc>>,
    pub issue: Option<String>,
    /// Les textes libres ont été effacés après régularisation.
    pub purge: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapportPurgeDto {
    pub purges: Vec<Uuid>,
}

/// Une tranche d'ancienneté du tableau des impayés. Sous le seuil de diffusion, les effectifs et montants sont masqués.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrancheImpayesDto {
    pub libelle: String,
    pub masquee: bool,
    pub nb_foyers: Option<i64>,
    pub total_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableauImpayesDto {
    pub seuil_diffusion: i64,
    pub tranches: Vec<TrancheImpayesDto>,
}
