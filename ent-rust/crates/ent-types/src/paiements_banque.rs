//! Paiements (socle 25, lots P5a et P5b) : relevés bancaires, rapprochement automatique et file d'exceptions
//! (`docs/socles/25_PAIEMENTS.md` §9, §15.7 ; PAY-175 à PAY-179). Routes `ent-api/src/paiements_banque.rs`.
//! Aucune logique métier ; aucun IBAN complet n'est jamais rendu (masque du compte porteur seulement).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/banque/profils` (PAY-108) : colonnes numérotées **à partir de 0**.
#[derive(Clone, Debug, Deserialize)]
pub struct ProfilImportBody {
    pub nom: String,
    /// Un caractère : `;` `,` tabulation ou `|`.
    pub separateur: String,
    #[serde(default = "vrai")]
    pub entete: bool,
    /// `jj/mm/aaaa`, `aaaa-mm-jj` ou `jj/mm/aa`.
    pub format_date: String,
    /// `,` ou `.`.
    pub decimal: String,
    pub col_date: i32,
    #[serde(default)]
    pub col_valeur: Option<i32>,
    pub col_libelle: i32,
    /// Montant signé… ou bien (exclusif) débit **et** crédit.
    #[serde(default)]
    pub col_montant: Option<i32>,
    #[serde(default)]
    pub col_debit: Option<i32>,
    #[serde(default)]
    pub col_credit: Option<i32>,
    #[serde(default)]
    pub col_reference: Option<i32>,
    #[serde(default)]
    pub col_e2e: Option<i32>,
    #[serde(default)]
    pub col_contrepartie: Option<i32>,
}

fn vrai() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfilImportDto {
    pub id: Uuid,
    pub nom: String,
    pub separateur: String,
    pub entete: bool,
    pub format_date: String,
    pub decimal: String,
    pub col_date: i32,
    pub col_valeur: Option<i32>,
    pub col_libelle: i32,
    pub col_montant: Option<i32>,
    pub col_debit: Option<i32>,
    pub col_credit: Option<i32>,
    pub col_reference: Option<i32>,
    pub col_e2e: Option<i32>,
    pub col_contrepartie: Option<i32>,
}

/// Début du refus (409) quand le compte porteur d'un relevé n'est pas connu : l'écran propose alors de le confirmer.
pub const COMPTE_RELEVE_INCONNU: &str =
    "ce relevé vient d'un compte bancaire que l'établissement n'a pas enregistré";

/// `POST /paiements/banque/releves` (PAY-175) : le fichier est envoyé en texte (XML camt ou CSV).
#[derive(Clone, Debug, Deserialize)]
pub struct ImporterReleveBody {
    /// `camt` (053 ou 054, reconnu par le document) ou `csv`.
    pub format: String,
    pub contenu: String,
    /// Obligatoire pour un CSV.
    #[serde(default)]
    pub profil_id: Option<Uuid>,
    /// Vrai : la comptabilité a vérifié que le compte du relevé est bien le sien (demandé la première fois qu'il est inconnu).
    #[serde(default)]
    pub compte_confirme: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReleveDto {
    pub id: Uuid,
    /// `camt053`, `camt054` ou `csv`.
    pub format: String,
    pub numero: Option<String>,
    /// `FR•• •••• •••• 2606` : jamais l'IBAN.
    pub compte_masque: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_lignes: i32,
    pub total_credits_centimes: i64,
    pub total_debits_centimes: i64,
    pub importe_le: DateTime<Utc>,
    pub nb_rapprochees: i64,
    pub nb_exceptions: i64,
    /// Vrai quand ce relevé existait déjà : il n'a produit **aucune** ligne nouvelle (R-P23).
    pub deja_importe: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImportReleveDto {
    pub releves: Vec<ReleveDto>,
    pub lignes_nouvelles: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapprochementDto {
    pub id: Uuid,
    pub ligne_id: Uuid,
    /// `prelevement`, `reglement`, `frais_bancaires`, `autre`.
    pub objet_type: String,
    pub objet_id: Option<Uuid>,
    pub foyer_id: Option<Uuid>,
    /// `auto` ou `manuel`.
    pub mode: String,
    /// Règle qui a rendu le lien certain : `e2e`, `reference_facture`, `montant_date`, `frais`, `manuel`.
    pub regle: String,
    pub ecriture_id: Option<Uuid>,
    pub motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    pub annule_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneReleveDto {
    pub id: Uuid,
    pub releve_id: Uuid,
    pub rang: i32,
    pub date_operation: NaiveDate,
    pub date_valeur: Option<NaiveDate>,
    /// Centimes signés : crédit > 0, débit < 0.
    pub montant_centimes: i64,
    pub libelle: String,
    pub reference: Option<String>,
    pub end_to_end_id: Option<String>,
    pub contrepartie_nom: Option<String>,
    pub code_banque: Option<String>,
    pub retour: bool,
    pub motif_retour: Option<String>,
    /// `rapprochee` ou `exception`.
    pub etat: String,
    pub rapprochement: Option<RapprochementDto>,
}

/// Proposition faite à la comptabilité pour une ligne de la file : **jamais appliquée seule**.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuggestionDto {
    /// `facture`, `reglement`.
    pub cible: String,
    pub objet_id: Uuid,
    pub foyer_id: Option<Uuid>,
    pub libelle: String,
    pub montant_centimes: i64,
    /// Pourquoi on la propose (« montant exact du reste dû », « nom proche »…).
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExceptionDto {
    pub ligne: LigneReleveDto,
    /// `credit_inconnu`, `debit_inconnu`, `ambigu`, `montant_different`, `prelevement_inexploitable`, `retour_apres_execution`.
    pub raison: String,
    pub explication: String,
    pub suggestions: Vec<SuggestionDto>,
}

/// `POST /paiements/banque/rapprochement` (PAY-176) : rapproche ce qui est **certain**, rien d'autre.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct RapprocherBody {
    #[serde(default)]
    pub releve_id: Option<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RapprochementResultatDto {
    pub examinees: i64,
    pub prelevements_executes: i64,
    pub prelevements_rejetes: i64,
    pub virements_imputes: i64,
    pub reglements_lies: i64,
    pub frais_bancaires: i64,
    /// Lignes laissées à la comptabilité (file d'exceptions).
    pub exceptions: i64,
    /// Part rapprochée automatiquement parmi les lignes examinées, en pourcentage entier.
    pub taux_auto_pct: i64,
}

/// `POST /paiements/banque/lignes/{id}/affectation` (PAY-177) : choix **humain** pour une ligne de la file.
#[derive(Clone, Debug, Deserialize)]
pub struct AffecterBody {
    /// `reglement` (règlement déjà saisi), `facture` (virement identifié par la comptabilité, imputé sur cette pièce),
    /// `frais_bancaires`, `autre` (motif obligatoire : subvention, remboursement reçu…).
    pub cible: String,
    #[serde(default)]
    pub objet_id: Option<Uuid>,
    #[serde(default)]
    pub motif: Option<String>,
}

/// `POST /paiements/banque/rapprochements/{id}/annulation` (PAY-179).
#[derive(Clone, Debug, Deserialize)]
pub struct AnnulerRapprochementBody {
    pub motif: String,
}

/// `GET /paiements/banque/etat?mois=2026-09` (PAY-178).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatRapprochementDto {
    pub mois: String,
    pub lignes: i64,
    pub rapprochees_auto: i64,
    pub rapprochees_manuel: i64,
    pub exceptions: i64,
    pub taux_auto_pct: i64,
    pub credits_centimes: i64,
    pub debits_centimes: i64,
    pub exceptions_credits_centimes: i64,
    pub exceptions_debits_centimes: i64,
}
