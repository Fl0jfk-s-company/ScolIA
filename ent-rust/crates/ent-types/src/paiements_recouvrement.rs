//! Paiements (socle 25, lots P6a et P6b) : parcours de relance gradué, situations choisies par la comptabilité, plans
//! d'apurement signés (`docs/socles/25_PAIEMENTS.md` §10). Routes `ent-api/src/paiements_recouvrement.rs`. Aucune logique
//! métier ici ; **aucun frais de relance** (CPCE L. 111-8) : aucun champ de frais n'existe.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/recouvrement/situations` : la comptabilité **choisit** la situation d'un foyer (jamais déduite par l'IA).
#[derive(Clone, Debug, Deserialize)]
pub struct PoserSituationBody {
    pub foyer_id: Uuid,
    /// `oubli`, `contestation`, `plan`, `difficulte`, `deuil`, `conflit_parental`, `procedure`, `autre`.
    pub code: String,
    pub motif: String,
    #[serde(default)]
    pub debut_le: Option<NaiveDate>,
}

/// Motif facultatif ou obligatoire selon la décision (annulation d'une relance, fin d'une situation, refus d'un plan…).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MotifRecouvrementBody {
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SituationDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub debut_le: NaiveDate,
    pub fin_le: Option<NaiveDate>,
    pub motif: String,
    /// La situation suspend toute relance tant qu'elle est ouverte.
    pub suspend_relances: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RelanceParcoursDto {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    /// 0 information (J-3), 1 rappel courtois (J+7), 2 relance et proposition de plan (J+30), 3 mise en demeure (J+60,
    /// direction), 4 médiation ou recouvrement (direction).
    pub palier: i16,
    pub palier_libelle: String,
    /// `proposee`, `envoyee`, `annulee`.
    pub etat: String,
    pub montant_du_centimes: i64,
    pub jours_retard: i32,
    pub envoi_prevu_le: NaiveDate,
    pub propose_le: DateTime<Utc>,
    pub decide_le: Option<DateTime<Utc>>,
    /// Les paliers 3 et 4 sont décidés par la direction (N3).
    pub decision_direction_requise: bool,
    pub motif_decision: Option<String>,
    /// Une situation ou un plan signé suspend cette proposition : elle ne peut pas être envoyée.
    pub suspendue: bool,
    pub suspendue_par: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DossierRecouvrementDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub etat: String,
    pub ouvert_le: NaiveDate,
    pub plus_ancienne_echeance: NaiveDate,
    pub montant_du_centimes: i64,
    pub palier_courant: Option<i16>,
    /// Alerte de prescription : la plus ancienne échéance a plus de 18 mois (R-P14).
    pub prescription_alerte: bool,
    pub prescription_le: NaiveDate,
    pub situations: Vec<SituationDto>,
    pub plan: Option<PlanDto>,
    pub relances: Vec<RelanceParcoursDto>,
}

/// Résultat du balayage (`POST /paiements/recouvrement/balayage`) : aucune relance n'est envoyée par ce passage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BalayageRelancesDto {
    pub dossiers_ouverts: i64,
    pub dossiers_clos: i64,
    pub propositions: i64,
    pub suspendus: i64,
    pub alertes_prescription: i64,
}

/// Vue de la famille : relances envoyées au payeur et plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MesRelancesDto {
    pub relances: Vec<RelanceFamilleDto>,
    pub plans: Vec<PlanDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RelanceFamilleDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub palier: i16,
    pub palier_libelle: String,
    pub montant_du_centimes: i64,
    pub decide_le: Option<DateTime<Utc>>,
    /// Le payeur peut demander un plan d'apurement (palier 2 et au-delà, ou situation de difficulté).
    pub plan_possible: bool,
}

// ── Plans d'apurement ──────────────────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/plans/demande` : le **payeur** demande un plan (montant mensuel et jour souhaités).
#[derive(Clone, Debug, Deserialize)]
pub struct DemanderPlanBody {
    pub foyer_id: Uuid,
    pub mensuel_centimes: i64,
    pub jour: i16,
    #[serde(default)]
    pub message: Option<String>,
}

/// `POST /paiements/plans` : la comptabilité propose un plan (réponse à une demande, ou initiative).
#[derive(Clone, Debug, Deserialize)]
pub struct ProposerPlanBody {
    pub foyer_id: Uuid,
    pub payeur_user_id: Uuid,
    /// Demande de la famille à laquelle on répond.
    #[serde(default)]
    pub plan_id: Option<Uuid>,
    pub premiere_echeance: NaiveDate,
    pub nb_echeances: i32,
    /// Montant couvert ; par défaut la totalité du dû. Jamais plus que le dû.
    #[serde(default)]
    pub total_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcheancePlanDto {
    pub rang: i32,
    pub date_echeance: NaiveDate,
    pub montant_centimes: i64,
    /// `a_venir`, `payee`, `manquee`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub payeur_user_id: Uuid,
    /// `comptabilite` ou `famille`.
    pub origine: String,
    /// `demande`, `propose`, `actif`, `honore`, `revoque`, `refuse`, `annule`.
    pub etat: String,
    pub demande_mensuel_centimes: Option<i64>,
    pub demande_jour: Option<i16>,
    pub demande_message: Option<String>,
    pub total_centimes: Option<i64>,
    pub nb_echeances: Option<i32>,
    pub echeances: Vec<EcheancePlanDto>,
    pub signe_le: Option<DateTime<Utc>>,
    pub revocation_proposee_le: Option<NaiveDate>,
    pub motif: Option<String>,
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

/// Preuve de signature **vérifiable** : le texte est recalculé et comparé à l'empreinte conservée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreuveSignatureDto {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub signataire_user_id: Uuid,
    pub texte_version: String,
    pub texte_signe: String,
    pub texte_sha256: String,
    pub texte_verifie: bool,
    pub signe_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BalayagePlansDto {
    pub echeances_payees: i64,
    pub echeances_manquees: i64,
    pub revocations_proposees: i64,
    pub plans_honores: i64,
}
