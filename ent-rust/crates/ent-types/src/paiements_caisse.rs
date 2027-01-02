//! Paiements (socle 25, lot P1a) : caisses, sessions, mouvements et clôture (`docs/socles/25_PAIEMENTS.md` §8, §15.5 ;
//! PAY-158, PAY-159, PAY-161, PAY-166). Routes `ent-api/src/paiements_caisse.rs`. Aucune logique métier.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /paiements/caisses`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreerCaisseBody {
    pub libelle: String,
    #[serde(default)]
    pub lieu: Option<String>,
    /// `permanente` (défaut) ou `temporaire` (par exemple un voyage).
    #[serde(default)]
    pub nature: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaisseDto {
    pub id: Uuid,
    pub libelle: String,
    pub lieu: Option<String>,
    pub nature: String,
    /// `active` ou `archivee`.
    pub etat: String,
    /// Session ouverte, s'il y en a une.
    pub session_ouverte_id: Option<Uuid>,
    /// Solde théorique de la session ouverte (fond + mouvements).
    pub solde_theorique_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionDto {
    pub id: Uuid,
    pub caisse_id: Uuid,
    /// `ouverte` ou `close`.
    pub statut: String,
    pub fond_ouverture_centimes: i64,
    pub ouverte_le: DateTime<Utc>,
    pub close_le: Option<DateTime<Utc>>,
    pub solde_theorique_centimes: i64,
    pub compte_centimes: Option<i64>,
    pub ecart_centimes: Option<i64>,
    pub motif_ecart: Option<String>,
    pub double_comptage: Option<bool>,
}

/// `POST /paiements/caisses/{id}/mouvements`. Nature : `encaissement` (avec `reglement_id`, espèces seulement),
/// `apport`, `retrait` (avec `motif`), `remise_banque` (avec `reference` du bordereau). Le montant est positif :
/// le sens vient de la nature.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MouvementBody {
    pub nature: String,
    #[serde(default)]
    pub montant_centimes: Option<i64>,
    #[serde(default)]
    pub reglement_id: Option<Uuid>,
    /// Encaissement d'une recharge de porte-monnaie en espèces (à la place d'un règlement).
    #[serde(default)]
    pub recharge_id: Option<Uuid>,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouvementDto {
    pub id: Uuid,
    pub session_id: Uuid,
    pub nature: String,
    /// Signé : positif entre en caisse, négatif en sort.
    pub montant_centimes: i64,
    pub reglement_id: Option<Uuid>,
    pub contre_passe_id: Option<Uuid>,
    pub reference: Option<String>,
    pub motif: Option<String>,
    pub cree_le: DateTime<Utc>,
}

/// `POST /paiements/mouvements/{id}/contre-passation`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContrePasserBody {
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct LigneComptage {
    pub coupure_centimes: i32,
    pub quantite: i32,
}

/// `POST /paiements/sessions/{id}/cloture`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CloturerBody {
    pub comptage: Vec<LigneComptage>,
    /// Second comptage, exigé au-delà du seuil (S-170) ; il doit donner le même total.
    #[serde(default)]
    pub second_comptage: Option<Vec<LigneComptage>>,
    /// Exigé quand le comptage diffère du solde théorique.
    #[serde(default)]
    pub motif_ecart: Option<String>,
}

// ── Enveloppes de l'accueil (lot P1b) ───────────────────────────────────────────────────────────────────────────────

/// `POST /paiements/enveloppes` (PAY-156) : l'accueil enregistre une enveloppe « à remettre ».
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecevoirEnveloppeBody {
    /// `cheque`, `especes` ou `autre`.
    pub moyen: String,
    pub montant_declare_centimes: i64,
    /// Compte du payeur présumé, s'il est connu.
    #[serde(default)]
    pub compte_id: Option<Uuid>,
    /// Famille ou élève de la part de qui l'enveloppe est déposée (l'accueil n'a pas la liste des comptes).
    #[serde(default)]
    pub depose_par: Option<String>,
}

/// `POST /paiements/enveloppes/{id}/reception` (PAY-157) : la comptabilité compte ce qu'elle reçoit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReceptionnerEnveloppeBody {
    pub montant_compte_centimes: i64,
    /// Exigé quand le montant compté diffère du montant déclaré (CF-62).
    #[serde(default)]
    pub motif_ecart: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnveloppeDto {
    pub id: Uuid,
    pub moyen: String,
    pub montant_declare_centimes: i64,
    /// Numéro du reçu d'accueil remis au déposant.
    pub numero_recu: i32,
    pub compte_id: Option<Uuid>,
    #[serde(default)]
    pub depose_par: Option<String>,
    /// `a_remettre`, `receptionnee` ou `annulee`.
    pub statut: String,
    pub recue_le: DateTime<Utc>,
    pub montant_compte_centimes: Option<i64>,
    pub motif_ecart: Option<String>,
    /// Règlement saisi à partir de cette enveloppe, une fois la réception faite (migration 6996).
    #[serde(default)]
    pub reglement_id: Option<Uuid>,
}

/// `POST /paiements/enveloppes/{id}/reglement` : la comptabilité relie l'enveloppe comptée au règlement qu'elle vient de saisir.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RattacherReglementBody {
    pub reglement_id: Uuid,
}

// ── Bordereaux de remise de chèques (lot P1c) ───────────────────────────────────────────────────────────────────────

/// `POST /paiements/remises` (PAY-160) : remet ces règlements en chèque à la banque (500 au plus, sans doublon).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreerRemiseBody {
    pub reglement_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseDto {
    pub id: Uuid,
    /// Numéro du bordereau, continu par établissement.
    pub numero: i32,
    pub nombre: i32,
    pub total_centimes: i64,
    pub cree_le: DateTime<Utc>,
    pub reglement_ids: Vec<Uuid>,
    /// Chèques du bordereau et nom de l'établissement : donnés à l'ouverture d'un bordereau, pas dans la liste.
    #[serde(default)]
    pub lignes: Vec<RemiseLigneDto>,
    #[serde(default)]
    pub etablissement: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseLigneDto {
    pub famille: String,
    /// Numéro du chèque saisi à l'encaissement.
    pub reference: Option<String>,
    pub montant_centimes: i64,
    pub recu_le: chrono::NaiveDate,
}

/// Recharge de porte-monnaie en espèces pas encore entrée en caisse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RechargeAEntrerDto {
    pub id: Uuid,
    pub eleve: String,
    pub montant_centimes: i64,
    pub jour: chrono::NaiveDate,
}
