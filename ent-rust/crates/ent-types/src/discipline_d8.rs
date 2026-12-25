//! Discipline (socle 13, lot D8) : suivi éducatif (équipe, entrées par visibilité, engagements, bilan), mesures
//! éducatives (catalogue, prévision, réalisation) et commission éducative (membres, cas, séances, examen). JSON des
//! structures d'`ent-db::discipline_d8` et des entrées d'`ent-api::discipline_d8` (champs inconnus ignorés, codes en
//! chaînes). Aucune logique métier : droits, appartenance à l'équipe, confidentialité des entrées, délais et refus sont
//! décidés par le serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── Vues ───────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureTypeDto {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub actif: bool,
    pub ordre: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub motif: String,
    pub objectifs: String,
    pub referent_user_id: Uuid,
    pub referent_nom: Option<String>,
    pub bilan_prevu_le: NaiveDate,
    pub etat: String,
    pub clos_le: Option<DateTime<Utc>>,
    pub bilan: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreSuiviDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntreeDto {
    pub id: Uuid,
    pub nature: String,
    pub tenue_le: NaiveDate,
    pub auteur_user_id: Uuid,
    pub visibilite: String,
    pub texte: String,
    pub presents: Option<String>,
    pub signe_eleve_le: Option<NaiveDate>,
    pub signe_representant_le: Option<NaiveDate>,
    pub retire_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub nature: String,
    pub origine_type: String,
    pub origine_id: Uuid,
    pub precision_texte: Option<String>,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
    pub etat: String,
    pub fin: Option<NaiveDate>,
    pub bilan: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviDetailDto {
    pub suivi: SuiviDto,
    pub equipe: Vec<MembreSuiviDto>,
    pub entrees: Vec<EntreeDto>,
    /// Entrées confidentielles qu'on ne lit pas : on sait qu'elles existent, pas ce qu'elles disent.
    pub entrees_non_lues: usize,
    pub mesures: Vec<MesureDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastilleSuiviDto {
    pub en_cours: bool,
    pub referent_nom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntreeFamilleDto {
    pub nature: String,
    pub tenue_le: NaiveDate,
    pub texte: String,
    pub signe_eleve_le: Option<NaiveDate>,
    pub signe_representant_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviFamilleDto {
    pub numero: String,
    pub motif: String,
    pub ouvert_le: DateTime<Utc>,
    pub en_cours: bool,
    pub referent_nom: Option<String>,
    pub entrees: Vec<EntreeFamilleDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreCommissionDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceCommissionDto {
    pub id: Uuid,
    pub numero: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub president_user_id: Uuid,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub reprise: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub motif: String,
    pub expose: String,
    pub propose_par: Uuid,
    pub etat: String,
    pub saisi_le: Option<DateTime<Utc>>,
    pub seance_id: Option<Uuid>,
    pub horaire: Option<DateTime<Utc>>,
    pub invitation_le: Option<DateTime<Utc>>,
    pub presents: Option<String>,
    pub propositions: Option<String>,
    pub compte_rendu: Option<String>,
    pub examine_le: Option<DateTime<Utc>>,
    pub etat_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceCommissionDetailDto {
    pub seance: SeanceCommissionDto,
    pub cas: Vec<CasDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscriptionDto {
    pub cas: CasDto,
    /// Texte de l'invitation adressée à la famille (l'envoi est fait par le serveur).
    pub invitation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasExamineDto {
    pub cas: CasDto,
    pub mesures: Vec<MesureDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheancesEducativesDto {
    pub bilans_suivis: Vec<SuiviDto>,
    pub bilans_mesures: Vec<MesureDto>,
    pub cas_a_saisir: Vec<CasDto>,
    pub cas_a_inscrire: Vec<CasDto>,
}

// ── Corps envoyés ──────────────────────────────────────────────────────────────────────────────────────────

/// `POST /discipline/mesures/types`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureTypeBody {
    pub nature: String,
    pub libelle: String,
    pub ordre: i16,
}

/// `POST /discipline/mesures/types/{id}/actif`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActifBody {
    pub actif: bool,
}

/// `POST /discipline/suivis`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirSuiviBody {
    pub eleve_id: Uuid,
    pub motif: String,
    pub objectifs: String,
    pub referent_user_id: Uuid,
    pub bilan_prevu_le: NaiveDate,
    pub equipe: Vec<Uuid>,
}

/// `POST /discipline/suivis/{id}/membres`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreBody {
    pub user_id: Uuid,
}

/// `POST /discipline/suivis/{id}/entrees`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntreeBody {
    pub nature: String,
    pub tenue_le: NaiveDate,
    pub visibilite: String,
    pub texte: String,
    pub presents: Option<String>,
}

/// Retrait d'une entrée, d'un cas, annulation d'une séance : un motif écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifBody {
    pub motif: String,
}

/// `POST /discipline/suivis/entrees/{id}/signature`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureBody {
    pub signataire: String,
    pub le: NaiveDate,
}

/// `POST /discipline/suivis/{id}/cloture`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanBody {
    pub bilan: String,
}

/// `POST /discipline/mesures`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureBody {
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub origine: String,
    pub origine_id: Uuid,
    pub precision: Option<String>,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
}

/// `POST /discipline/mesures/{id}/geste` : `demarrer`, `realiser` (bilan) ou `abandonner` (motif).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GesteMesureBody {
    pub geste: String,
    pub texte: Option<String>,
}

/// `POST /discipline/commission/membres`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreCommissionBody {
    pub user_id: Uuid,
    pub qualite: String,
    pub debut: Option<NaiveDate>,
}

/// `POST /discipline/commission/membres/{id}/fin`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinMembreBody {
    pub fin: NaiveDate,
    pub motif: String,
}

/// `POST /discipline/commission/cas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasBody {
    pub eleve_id: Uuid,
    pub motif: String,
    pub expose: String,
}

/// `POST /discipline/commission/cas/{id}/saisine`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaisineBody {
    pub accepter: bool,
    pub motif: Option<String>,
}

/// Mesure proposée par la commission à l'examen d'un cas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureProposeeBody {
    pub type_id: Uuid,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
    pub precision: Option<String>,
}

/// `POST /discipline/commission/cas/{id}/examen`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamenBody {
    pub presents: Option<String>,
    pub propositions: Option<String>,
    pub compte_rendu: String,
    pub mesures: Vec<MesureProposeeBody>,
}

/// `POST /discipline/commission/seances`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceCommissionBody {
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub president_user_id: Uuid,
}

/// `POST /discipline/commission/seances/{id}/cas`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscriptionBody {
    pub cas_id: Uuid,
    pub horaire: DateTime<Utc>,
}
