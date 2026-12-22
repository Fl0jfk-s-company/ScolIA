//! Paiements (socle 25, lot P1d) : règlements au guichet, reçus et quittances stockés, chèques en série, annulation
//! (`docs/socles/25_PAIEMENTS.md` §8 ; PAY-153, PAY-163, PAY-165, PAY-219). Routes `ent-api/src/paiements_reglement.rs`.
//! Aucune logique métier. Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::finances::ImputationDto;

/// Une part du règlement désignée par la famille ou le guichet (PAY-219) ; le reste va aux plus anciennes pièces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImputationDemandee {
    pub facture_id: Uuid,
    pub montant_centimes: i64,
}

/// `POST /paiements/reglements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncaisserBody {
    pub foyer_id: Uuid,
    /// `especes`, `cheque`, `virement`, `cb` ou `autre`.
    pub moyen: String,
    pub montant_centimes: i64,
    #[serde(default)]
    pub recu_le: Option<NaiveDate>,
    /// Numéro de chèque, référence du virement…
    #[serde(default)]
    pub reference: Option<String>,
    /// Qui a payé, si ce n'est pas le payeur du compte (un tiers : grand-parent, employeur).
    #[serde(default)]
    pub payeur_libelle: Option<String>,
    /// Imputation désignée ; absente ou vide : les plus anciennes pièces d'abord.
    #[serde(default)]
    pub imputations: Option<Vec<ImputationDemandee>>,
    /// Clé aléatoire choisie par le client pour un envoi. Même clé et même contenu : le règlement déjà enregistré est rendu, rien
    /// n'est écrit deux fois. Même clé et contenu différent : refus (409).
    #[serde(default)]
    pub cle_idempotence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneRecuDto {
    pub rang: i16,
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub montant_centimes: i64,
    pub reste_apres_centimes: i64,
}

/// Un reçu, une quittance ou une pièce d'annulation, tel qu'il a été stocké.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecuDto {
    pub id: Uuid,
    pub numero: String,
    /// `recu`, `quittance` ou `annulation`.
    pub nature: String,
    pub foyer_id: Uuid,
    pub reglement_id: Uuid,
    pub facture_id: Option<Uuid>,
    pub montant_centimes: i64,
    pub moyen: String,
    pub date_effet: NaiveDate,
    pub payeur_libelle: Option<String>,
    pub reference: Option<String>,
    /// Pièce annulée (nature `annulation` seulement).
    pub recu_annule_id: Option<Uuid>,
    pub empreinte: String,
    pub emis_le: DateTime<Utc>,
    pub lignes: Vec<LigneRecuDto>,
    /// L'empreinte recalculée à partir du contenu stocké est celle qui a été scellée.
    pub conforme: bool,
}

/// Résultat d'un encaissement : le règlement, ce qu'il a soldé, son reçu et les quittances des pièces soldées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncaissementDto {
    pub reglement_id: Uuid,
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    pub moyen: String,
    pub recu_le: NaiveDate,
    /// Part non imputée (trop-perçu, restée au crédit du foyer).
    pub non_impute_centimes: i64,
    pub imputations: Vec<ImputationDto>,
    pub recu: RecuDto,
    pub quittances: Vec<RecuDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneSerie {
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    #[serde(default)]
    pub reference: Option<String>,
    /// Tireur du chèque s'il diffère du payeur du compte.
    #[serde(default)]
    pub payeur_libelle: Option<String>,
}

/// `POST /paiements/reglements/serie` : des chèques saisis d'affilée (septembre), contrôlés contre le bordereau.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieBody {
    pub total_bordereau_centimes: i64,
    #[serde(default)]
    pub recu_le: Option<NaiveDate>,
    pub lignes: Vec<LigneSerie>,
    /// Clé de l'envoi (90 caractères au plus) : chaque chèque a la clé `{clé}-{rang}`, un nouvel essai ne double aucun chèque.
    #[serde(default)]
    pub cle_idempotence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieEnregistreeDto {
    /// Rang de la ligne dans la saisie (à partir de 1).
    pub rang: i32,
    pub reglement_id: Uuid,
    pub recu_numero: String,
    pub montant_centimes: i64,
    pub non_impute_centimes: i64,
    /// Déjà enregistré par un envoi précédent de la même série.
    #[serde(default)]
    pub deja: bool,
}

/// Une ligne refusée : elle n'empêche pas les autres, elle part dans la file d'exceptions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieExceptionDto {
    pub rang: i32,
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerieDto {
    pub total_bordereau_centimes: i64,
    pub total_enregistre_centimes: i64,
    pub enregistres: Vec<SerieEnregistreeDto>,
    pub exceptions: Vec<SerieExceptionDto>,
}

/// `POST /paiements/reglements/{id}/annulation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerReglementBody {
    /// `erreur_saisie` (avant la remise en banque) ou `cheque_impaye` (après).
    pub nature: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulationDto {
    pub reglement_id: Uuid,
    pub nature: String,
    pub motif: String,
    /// Factures redevenues exigibles.
    pub factures_rouvertes: Vec<Uuid>,
    /// Pièce d'annulation du reçu.
    pub recu: RecuDto,
    pub annule_le: DateTime<Utc>,
}

/// Une ligne de la liste des règlements d'un foyer ou du jour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementListeDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub montant_centimes: i64,
    pub moyen: String,
    pub reference: Option<String>,
    pub recu_le: NaiveDate,
    pub non_impute_centimes: i64,
    pub recu_id: Option<Uuid>,
    pub recu_numero: Option<String>,
    /// Remis en banque (bordereau de remise de chèques) ou entré en caisse.
    pub remis: bool,
    /// `erreur_saisie` ou `cheque_impaye` si annulé.
    pub annule: Option<String>,
}
