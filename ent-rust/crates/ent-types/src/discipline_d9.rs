//! Discipline (socle 13, lot D9) : harcèlement. Recueil des signalements (tout compte), situations (référents,
//! personnes, étapes du protocole, faits établis, suites liées, transmissions, clôture), éloignements, mesures de
//! protection de l'élève cible et vue de sa famille. JSON des structures d'`ent-db::discipline_d9` et des entrées
//! d'`ent-api::discipline_d9` (champs inconnus ignorés, codes en chaînes). Aucune logique métier : droits,
//! désignation comme référent, situations sensibles, anonymat, accord de la cible et refus sont décidés par le serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── Vues ───────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccuseSignalementDto {
    pub numero: String,
    pub recu_le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonSignalementDto {
    pub numero: String,
    pub nature: String,
    pub recu_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalementDto {
    pub id: Uuid,
    pub numero: String,
    pub source: String,
    pub nature: String,
    pub cadre: String,
    pub recit: String,
    pub eleve_id: Option<Uuid>,
    pub anonyme: bool,
    /// Absent quand le signalant a choisi l'anonymat.
    pub signalant_nom: Option<String>,
    pub recu_le: DateTime<Utc>,
    pub etat: String,
    pub situation_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationDto {
    pub id: Uuid,
    pub numero: String,
    pub source: String,
    pub nature: String,
    pub protocole: String,
    pub sensible: bool,
    pub etat: String,
    pub faits_etablis_le: Option<NaiveDate>,
    pub famille_non_informee: bool,
    pub issue: Option<String>,
    pub close_le: Option<DateTime<Utc>>,
    pub bilan: Option<String>,
    pub point_suivi_le: Option<NaiveDate>,
    pub point_suivi_fait_le: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneSituationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub id: Uuid,
    pub etape: String,
    pub prevue_le: Option<NaiveDate>,
    pub faite_le: Option<NaiveDate>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(rename = "type")]
    pub type_mesure: String,
    pub precision_texte: Option<String>,
    pub responsable_user_id: Uuid,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloignementDto {
    pub id: Uuid,
    pub eleve_a_id: Uuid,
    pub eleve_b_id: Uuid,
    pub portee: String,
    pub origine_type: String,
    pub origine_id: Uuid,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub leve_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienDto {
    pub id: Uuid,
    pub nature: String,
    pub objet_id: Uuid,
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionDto {
    pub id: Uuid,
    pub destinataire: String,
    pub transmise_le: NaiveDate,
    pub reference: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationDetailDto {
    pub situation: SituationDto,
    pub signalement: Option<SignalementDto>,
    pub personnes: Vec<PersonneSituationDto>,
    pub referents: Vec<ReferentDto>,
    pub etapes: Vec<EtapeDto>,
    pub protections: Vec<ProtectionDto>,
    pub eloignements: Vec<EloignementDto>,
    pub liens: Vec<LienDto>,
    pub transmissions: Vec<TransmissionDto>,
    /// Auteurs contre qui une suite disciplinaire reste à engager.
    pub suites_dues: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsigneDto {
    pub autre_eleve_id: Uuid,
    pub autre_eleve: String,
    pub portee: String,
    pub depuis: NaiveDate,
    pub jusqu_au: Option<NaiveDate>,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutreSituationDto {
    pub numero: String,
    pub nature: String,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    pub faits_etablis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureFamilleDto {
    pub libelle: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationFamilleDto {
    pub numero: String,
    pub prise_en_charge: bool,
    pub close: bool,
    pub mesures: Vec<MesureFamilleDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InformationFamilleDto {
    pub texte: String,
    pub etape_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdDto {
    pub id: Uuid,
}

// ── Corps envoyés ──────────────────────────────────────────────────────────────────────────────────────────

/// `POST /discipline/signalements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalerBody {
    pub nature: String,
    pub cadre: String,
    pub recit: String,
    pub eleve_id: Option<Uuid>,
    pub anonyme: bool,
    pub temoin: bool,
}

/// `POST /discipline/situations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirSituationBody {
    pub signalement_id: Option<Uuid>,
    pub source: String,
    pub nature: String,
    pub protocole_phare: bool,
    pub referents: Vec<Uuid>,
    pub cibles: Vec<Uuid>,
    pub auteurs: Vec<Uuid>,
    pub temoins: Vec<Uuid>,
}

/// Motif écrit (signalement non fondé, famille non informée, levée d'un éloignement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifBody {
    pub motif: String,
}

/// `POST /discipline/situations/{id}/personnes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneBody {
    pub eleve_id: Uuid,
    pub role: String,
}

/// `POST /discipline/situations/{id}/referents`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferentBody {
    pub user_id: Uuid,
}

/// `POST /discipline/situations/{id}/etapes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrevoirEtapeBody {
    pub etape: String,
    pub prevue_le: NaiveDate,
}

/// `POST /discipline/situations/{id}/etapes/faite`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaireEtapeBody {
    pub etape: String,
    pub note: Option<String>,
}

/// `POST /discipline/situations/{id}/faits-etablis`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitsEtablisBody {
    pub le: NaiveDate,
}

/// `POST /discipline/situations/{id}/suites`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteBody {
    pub nature: String,
    pub objet_id: Uuid,
    pub eleve_id: Uuid,
}

/// `POST /discipline/situations/{id}/transmissions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionBody {
    pub destinataire: String,
    pub transmise_le: NaiveDate,
    pub reference: Option<String>,
    pub note: Option<String>,
}

/// `POST /discipline/situations/{id}/information-famille`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveBody {
    pub eleve_id: Uuid,
}

/// `POST /discipline/situations/{id}/cloture`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClotureBody {
    pub issue: String,
    pub bilan: String,
    pub point_suivi_le: NaiveDate,
}

/// `POST /discipline/eloignements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EloignerBody {
    pub situation_id: Uuid,
    pub eleve_x: Uuid,
    pub eleve_y: Uuid,
    pub portee: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

/// `POST /discipline/protections`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtegerBody {
    pub situation_id: Uuid,
    pub eleve_id: Uuid,
    #[serde(rename = "type")]
    pub type_mesure: String,
    pub precision: Option<String>,
    pub responsable_user_id: Uuid,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

/// `POST /discipline/protections/{id}/fin`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinProtectionBody {
    pub fin: NaiveDate,
}
