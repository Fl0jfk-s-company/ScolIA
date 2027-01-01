//! Paiements (socle 25, lots P6a et P7) : situations de recouvrement, crédits et remboursements des familles
//! (`docs/socles/25_PAIEMENTS.md` §9 et P7). Routes `ent-api/src/paiements_recouvrement.rs`. Aucune logique métier ; aucun IBAN.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── P6a : situations ────────────────────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/situations` : la comptabilité choisit la situation d'un foyer (jamais déduite par l'IA).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct OuvrirSituationBody {
    pub foyer_id: Uuid,
    /// `oubli`, `contestation`, `plan`, `difficulte`, `deuil`, `conflit_parental`, `procedure`.
    pub code: String,
    pub motif: String,
    /// Aujourd'hui par défaut.
    #[serde(default)]
    pub debut: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CloreSituationBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SituationDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub code: String,
    pub libelle: String,
    /// Les relances du foyer sont suspendues tant que la situation est ouverte.
    pub suspend_relances: bool,
    pub motif: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub motif_cloture: Option<String>,
    pub ouverte_le: DateTime<Utc>,
}

/// Une échéance impayée qui approche de la prescription (alerte à 18 mois, R-P14).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlertePrescriptionDto {
    pub facture_id: Uuid,
    pub numero_facture: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub echeance: NaiveDate,
    pub reste_centimes: i64,
    /// Mois écoulés depuis l'échéance.
    pub mois_ecoules: i32,
}

// ── P7 : crédits et remboursements ──────────────────────────────────────────────────────────────────────────────

/// Excédent ou prime de bourse qui reste à verser à un foyer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BourseAVerserDto {
    /// `excedent` ou `prime`.
    pub nature: String,
    pub source_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    /// `None` : bénéficiaire incertain, crédit à saisir à la main.
    pub foyer_id: Option<Uuid>,
    pub libelle: String,
    pub montant_centimes: i64,
}

/// `POST /paiements/bourses-a-verser` : verse au foyer, sous forme de crédit (montant au plus ce qui reste dû).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerserBourseBody {
    pub nature: String,
    pub source_id: Uuid,
    #[serde(default)]
    pub montant_centimes: Option<i64>,
}

/// `POST /paiements/credits` : crédit né d'un geste (excédent de bourse ou de voyage, caution, départ), motif obligatoire.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CreerCreditBody {
    pub foyer_id: Uuid,
    /// `excedent_bourse`, `excedent_voyage`, `caution`, `depart`.
    pub origine: String,
    pub montant_centimes: i64,
    pub motif: String,
}

/// `GET /paiements/cautions/{foyer}` : ce que le foyer a versé au titre d'une caution, et ce qui reste à lui rendre.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CautionFoyerDto {
    /// Part caution des factures réellement réglées.
    pub encaissee_centimes: i64,
    /// Cautions reçues hors de l'ENT, déclarées à la main.
    pub declaree_centimes: i64,
    /// Restitutions déjà enregistrées au registre des crédits.
    pub rendue_centimes: i64,
    pub disponible_centimes: i64,
    /// Les déclarations faites à la main, la plus récente d'abord, annulées comprises.
    #[serde(default)]
    pub declarations: Vec<DeclarationCautionDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DeclarationCautionDto {
    pub id: Uuid,
    pub montant_centimes: i64,
    pub motif: String,
    pub declaree_le: DateTime<Utc>,
    /// Motif de l'annulation ; absent : la déclaration compte.
    #[serde(default)]
    pub annulation_motif: Option<String>,
}

/// `POST /paiements/cautions/declarations/{id}/annulation` : la déclaration était fausse.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AnnulerCautionBody {
    pub motif: String,
}

/// `POST /paiements/cautions/declarations` : caution reçue hors de l'ENT.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DeclarerCautionBody {
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    pub motif: String,
}

/// `POST /paiements/credits/{id}/imputation` : le payeur accepte d'imputer son crédit sur une pièce à venir de son foyer.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ImputerCreditBody {
    pub facture_id: Uuid,
    /// Tout le possible par défaut (le moindre du reste du crédit et du reste dû).
    #[serde(default)]
    pub montant_centimes: Option<i64>,
}

/// `POST /paiements/credits/{id}/remboursement` : demande de remboursement (par le payeur, ou par la comptabilité).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DemanderRemboursementBody {
    /// `virement` (vers l'IBAN du mandat actif) ou `cheque`.
    pub mode: String,
    /// Tout le reste du crédit par défaut.
    #[serde(default)]
    pub montant_centimes: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RemettreRemboursementBody {
    /// Référence du dépôt (portail bancaire, numéro de chèque).
    pub reference: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ExecuterRemboursementBody {
    /// Date de valeur constatée (relevé) ; à défaut, `mention` explique l'absence de relevé.
    pub execute_le: NaiveDate,
    #[serde(default)]
    pub mention: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AnnulerRemboursementBody {
    pub motif: String,
}

/// `POST /paiements/remboursements/{id}/rejet` : la banque a rejeté le virement (ou le chèque est revenu).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RejeterRemboursementBody {
    /// Date du rejet, lue sur le relevé.
    pub rejete_le: NaiveDate,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreditDto {
    pub id: Uuid,
    pub numero: i64,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub origine: String,
    pub libelle_origine: String,
    pub montant_centimes: i64,
    pub reste_centimes: i64,
    pub motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Posé quand le foyer a quitté l'établissement et que le crédit n'est toujours pas réglé.
    pub dormant_depuis: Option<NaiveDate>,
    /// Crédit saisi à la main sans second regard : ni imputable ni remboursable.
    #[serde(default)]
    pub attend_second_regard: bool,
    pub remboursements: Vec<RemboursementDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemboursementDto {
    pub id: Uuid,
    pub numero: i64,
    pub credit_id: Uuid,
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    pub mode: String,
    /// `a_valider`, `attente_seconde_validation`, `valide`, `remis`, `execute`, `annule`, `rejete` (par la banque).
    pub statut: String,
    /// IBAN du mandat, **masqué**.
    pub iban_masque: Option<String>,
    /// Placé dans un lot de virements (P7b) : il se remet et s'annule par le lot.
    #[serde(default)]
    pub en_lot: bool,
    /// Titulaire du compte du mandat : celui qui valide voit à qui part le virement.
    #[serde(default)]
    pub titulaire_mandat: Option<String>,
    pub seconde_validation_requise: bool,
    /// Pourquoi une seconde personne valide : `montant`, `cumul` (30 derniers jours) ou `iban_recent` (moins de 30 jours).
    #[serde(default)]
    pub second_regard_motif: Option<String>,
    /// IBAN récent : la remise n'est pas possible avant cet instant.
    #[serde(default)]
    pub remise_possible_le: Option<DateTime<Utc>>,
    pub demande_le: DateTime<Utc>,
    pub valide_1_le: Option<DateTime<Utc>>,
    pub valide_2_le: Option<DateTime<Utc>>,
    pub remis_le: Option<DateTime<Utc>>,
    pub reference_remise: Option<String>,
    pub execute_le: Option<NaiveDate>,
    pub execute_mention: Option<String>,
    pub motif_annulation: Option<String>,
    /// Rejet de la banque : le montant est revenu au crédit.
    #[serde(default)]
    pub rejete_le: Option<NaiveDate>,
    #[serde(default)]
    pub motif_rejet: Option<String>,
}

/// Ce que la famille voit de ses crédits : le reste, ce qu'elle peut en faire, où en est un remboursement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreditFamilleDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub libelle_origine: String,
    pub reste_centimes: i64,
    pub cree_le: DateTime<Utc>,
    /// Le virement est possible : le foyer a un mandat actif (IBAN masqué).
    pub iban_masque: Option<String>,
    pub remboursements: Vec<RemboursementFamilleDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemboursementFamilleDto {
    pub id: Uuid,
    pub montant_centimes: i64,
    pub mode: String,
    pub statut: String,
    pub demande_le: DateTime<Utc>,
    pub execute_le: Option<NaiveDate>,
}

/// Réponse d'une imputation : le crédit, l'encaissement posé sur la pièce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImputationDto {
    pub credit: CreditDto,
    pub facture_id: Uuid,
    pub montant_centimes: i64,
    pub facture_soldee: bool,
}

/// Rapport de la naissance des crédits (trop-perçus et avoirs non imputés repris dans le registre).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapportCreditsDto {
    pub crees: Vec<CreditDto>,
}
