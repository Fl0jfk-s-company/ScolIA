//! Paiements (socle 25, lot P9) : porte-monnaie de cantine (`docs/socles/25_PAIEMENTS.md` §15.10 ; PAY-205 à PAY-208 ;
//! R-F20, R-P24, S-177). Routes `ent-api/src/paiements_porte_monnaie.rs`. Aucune logique métier. Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// État d'un solde : jamais un refus de repas (R-F20), seulement une alerte à la famille.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtatSolde {
    Ok,
    /// Sous le seuil d'alerte : la famille est prévenue.
    Bas,
    /// Sous le plancher : le repas est servi quand même, le guichet est alerté.
    SousPlancher,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PorteMonnaieDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub foyer_id: Uuid,
    pub categorie: String,
    pub solde_centimes: i64,
    pub seuil_bas_centimes: i64,
    pub plancher_centimes: i64,
    pub etat: EtatSolde,
    pub ouvert_le: DateTime<Utc>,
}

/// `POST /paiements/porte-monnaies`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirPorteMonnaieBody {
    pub eleve_id: Uuid,
    pub foyer_id: Uuid,
    #[serde(default)]
    pub seuil_bas_centimes: Option<i64>,
    #[serde(default)]
    pub plancher_centimes: Option<i64>,
}

/// `POST /paiements/porte-monnaies/{id}/recharge`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechargeBody {
    pub montant_centimes: i64,
    /// `especes`, `cheque`, `virement`, `cb` ou `autre`.
    pub moyen: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    /// Clé aléatoire de l'envoi. Même clé et même contenu : la recharge déjà enregistrée est rendue ; contenu différent : refus (409).
    #[serde(default)]
    pub cle_idempotence: Option<String>,
}

/// `POST /paiements/porte-monnaies/{id}/mouvements/{mvt}/annulation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerMouvementBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouvementDto {
    pub id: Uuid,
    pub numero: String,
    /// `recharge`, `debit` ou `contre_passation`.
    pub nature: String,
    pub montant_centimes: i64,
    pub jour: NaiveDate,
    pub moyen: Option<String>,
    pub reference: Option<String>,
    pub motif: Option<String>,
    /// Le mouvement a été contre-passé (il reste lisible, jamais effacé).
    pub annule: bool,
    pub solde_apres_centimes: i64,
}

/// `PUT /paiements/porte-monnaies/tarifs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TarifBody {
    /// `midi`, `soir`, `etude`, `garderie` ou `autre`.
    pub kind: String,
    pub tarif_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TarifDto {
    pub kind: String,
    pub tarif_centimes: i64,
}

/// `GET /paiements/mon-porte-monnaie` : ce que voit la personne connectée. Un élève ne voit **que son solde** (R-P24, CF-72) ;
/// un payeur voit en plus les derniers mouvements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonPorteMonnaieDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub solde_centimes: i64,
    pub etat: EtatSolde,
    pub mouvements: Vec<MouvementDto>,
}

/// `GET /paiements/porte-monnaies/eleves` : un élève du foyer qui n'a pas encore de porte-monnaie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveSansPorteMonnaieDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
}
