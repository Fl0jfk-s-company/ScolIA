//! Paiements (socle 25, lots P3a et P3b) : créancier SEPA versionné, pré-notifications prouvées, lots de prélèvements
//! (`docs/socles/25_PAIEMENTS.md` §7.3 et §7.4). Routes `ent-api/src/paiements_prelevements.rs`. Aucune logique métier ;
//! aucun IBAN complet n'est jamais rendu : seul le masque l'est.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── P3a : créancier ─────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdresseCreancierDto {
    pub rue: String,
    #[serde(default)]
    pub numero: Option<String>,
    pub code_postal: String,
    pub ville: String,
    /// Code pays à deux lettres ; `FR` par défaut.
    #[serde(default)]
    pub pays: Option<String>,
}

/// `POST /paiements/creanciers` : proposer une nouvelle version du créancier (second validateur obligatoire).
#[derive(Clone, Debug, Deserialize)]
pub struct ProposerCreancierBody {
    #[serde(default)]
    pub serie: Option<String>,
    pub nom: String,
    pub ics: String,
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    pub adresse: AdresseCreancierDto,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MotifBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreancierDto {
    pub id: Uuid,
    pub serie: String,
    pub version: i32,
    pub nom: String,
    pub ics: String,
    pub iban_masque: String,
    pub bic: Option<String>,
    pub adresse: AdresseCreancierDto,
    /// `en_attente_second`, `actif`, `remplace`, `refuse`.
    pub etat: String,
    pub propose_par: Uuid,
    pub propose_le: DateTime<Utc>,
    pub valide_par: Option<Uuid>,
    pub valide_le: Option<DateTime<Utc>>,
    pub motif: Option<String>,
    pub utilisable_des: Option<DateTime<Utc>>,
    /// Actif et le délai de 24 h après un changement de compte est écoulé.
    pub utilisable: bool,
}

// ── P3a : pré-notifications ─────────────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/prenotifications/preparer` : prépare et remet les pré-notifications du foyer (ou de tous les foyers).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct PreparerPrenotificationsBody {
    #[serde(default)]
    pub foyer_id: Option<Uuid>,
}

/// `POST /paiements/prenotifications/{id}/courrier` : la comptabilité atteste la remise par courrier.
#[derive(Clone, Debug, Deserialize)]
pub struct RemiseCourrierBody {
    pub jour: NaiveDate,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcheancePrenotifieeDto {
    pub echeance_id: Uuid,
    pub facture_numero: String,
    pub libelle: String,
    pub montant_centimes: i64,
    pub date_prevue: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrenotificationDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub rum: String,
    /// `annuelle` ou `specifique`.
    pub nature: String,
    pub delai_jours: i16,
    pub echeances: Vec<EcheancePrenotifieeDto>,
    pub remise_in_app_le: Option<DateTime<Utc>>,
    pub remise_email_le: Option<DateTime<Utc>>,
    pub remise_courrier_le: Option<DateTime<Utc>>,
    pub courrier_reference: Option<String>,
    pub remise_prouvee_le: Option<DateTime<Utc>>,
    pub annulee_le: Option<DateTime<Utc>>,
    /// `a_remettre`, `remise_prouvee`, `annulee`.
    pub statut: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcartePrenotificationDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub motif: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RapportPrenotificationsDto {
    pub creees: i64,
    pub prouvees: i64,
    pub a_remettre: i64,
    pub ecartes: Vec<EcartePrenotificationDto>,
}

// ── P3b : lots ──────────────────────────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/lots` : prépare le lot d'un mois (`AAAA-MM`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PreparerLotBody {
    pub mois: String,
    #[serde(default)]
    pub serie: Option<String>,
    /// Familles retirées de ce lot à la main (PAY-132) : écartées et expliquées, reprises au lot suivant.
    #[serde(default)]
    pub exclure_foyers: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RemettreLotBody {
    /// `portail` (défaut) ou `ebics` (seulement si Q-P2).
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    /// Dépôt **déjà fait** à cette date, constaté après coup : le lot n'est plus revérifié (la banque a le fichier).
    #[serde(default)]
    pub depose_le: Option<NaiveDate>,
}

/// `POST /paiements/lots/{id}/annulation`.
#[derive(Clone, Debug, Deserialize)]
pub struct AnnulerLotPrelevementBody {
    pub motif: String,
    /// Obligatoire quand le fichier a été produit : la personne atteste qu'il n'a **pas** été déposé à la banque.
    #[serde(default)]
    pub non_depose: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControleLotDto {
    pub total_centimes: i64,
    pub nb_lignes: i32,
    pub mois_precedent_total_centimes: Option<i64>,
    pub mois_precedent_nb: Option<i32>,
    pub premieres_presentations: i32,
    pub representations: i32,
    pub montants_hors_norme: i32,
    /// Points d'attention en clair (écart au mois précédent, hors norme…).
    pub alertes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseDto {
    pub id: Uuid,
    pub nom_fichier: String,
    pub sha256: String,
    pub nb_transactions: i32,
    pub somme_centimes: i64,
    pub schema_version: String,
    pub controle: String,
    pub genere_le: DateTime<Utc>,
    pub remis_le: Option<DateTime<Utc>>,
    pub mode: Option<String>,
    pub reference_depot: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LotDto {
    pub id: Uuid,
    pub numero: i64,
    pub serie: String,
    pub mois: NaiveDate,
    /// `prepare`, `attente_seconde_validation`, `valide`, `remis`, `execute`, `annule`.
    pub statut: String,
    pub creancier_nom: String,
    pub creancier_ics: String,
    pub nb_lignes: i32,
    pub total_centimes: i64,
    pub nb_ecartes: i32,
    pub seconde_validation_requise: bool,
    pub seuil_seconde_validation_centimes: i64,
    pub valide_1_par: Option<Uuid>,
    pub valide_2_par: Option<Uuid>,
    pub annule_motif: Option<String>,
    pub controle: ControleLotDto,
    pub fichier: Option<RemiseDto>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LotLigneDto {
    pub prelevement_id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_numero: String,
    pub rum: String,
    pub iban_masque: String,
    pub montant_centimes: i64,
    pub date_execution: NaiveDate,
    pub sequence: String,
    pub presentation: i16,
    pub avenant: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EcarteLotDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_numero: Option<String>,
    pub code: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LotDetailDto {
    pub lot: LotDto,
    pub lignes: Vec<LotLigneDto>,
    pub ecartes: Vec<EcarteLotDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExecutionLotDto {
    pub executes: i64,
    pub montant_centimes: i64,
    /// Constaté sans relevé bancaire (J+5 ouvrés) : mention portée au journal.
    pub sans_releve: bool,
}
