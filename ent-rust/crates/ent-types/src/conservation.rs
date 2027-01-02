//! **Conservation, élimination et archives** (socle 27, paliers G6, G7, G8, G10 et versement aux archives).
//!
//! Les écrans ne montrent que des nombres, sauf dans un lot, un gel, une réquisition ou un versement, où le nom sert à
//! décider (R-RG32).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────────── Vue d'ensemble ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationDto {
    pub categories: Vec<ConservationCategorieDto>,
    /// Fins de conservation des douze prochains mois.
    pub echeances: Vec<ConservationEcheanceDto>,
    pub gels_ouverts: i64,
    pub gels_a_revoir: i64,
    pub categories_non_validees: i64,
    pub peut: ConservationDroitsDto,
}

/// Ce que la personne connectée peut faire ; le serveur revérifie à chaque geste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationDroitsDto {
    pub geler: bool,
    pub proposer_lot: bool,
    pub valider_lot: bool,
    pub saisir_visa: bool,
    pub requisitions: bool,
    pub archives: bool,
    pub preparer_fin_contrat: bool,
    pub approuver_fin_contrat: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationCategorieDto {
    pub code: String,
    pub libelle: String,
    pub actifs: i64,
    pub intermediaires: i64,
    /// Durée atteinte, hors gel et demande en cours : ce qu'un lot proposé aujourd'hui contiendrait.
    pub a_traiter: i64,
    /// Un lot est ouvert sur cette catégorie.
    pub lot_ouvert: Option<Uuid>,
    /// `destruction`, `anonymisation` ou `versement`.
    pub sort: String,
    /// Ce qui se passe quand la durée est atteinte, en clair.
    pub effet: String,
    pub regle_validee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationEcheanceDto {
    /// Premier jour du mois.
    pub mois: NaiveDate,
    pub libelle: String,
    pub nombre: i64,
}

// ───────────────────────────── Gels ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GelDto {
    pub id: Uuid,
    /// Nom de l'élève, ou nature de l'objet.
    pub libelle: String,
    /// `contentieux`, `recours`, `signalement`, `requisition`, `limitation`, `demande_droit` ou `creance`.
    pub motif: String,
    pub note: Option<String>,
    pub pose_le: DateTime<Utc>,
    pub revue_le: NaiveDate,
    pub a_revoir: bool,
    pub leve_le: Option<DateTime<Utc>>,
    pub leve_motif: Option<String>,
    /// Faux pour un gel qui tombe avec sa demande, sa créance ou sa réquisition.
    pub levable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoserGelReq {
    pub eleve_id: Uuid,
    pub motif: String,
    pub note: Option<String>,
    pub revue_le: NaiveDate,
}

/// RGP-275 : un dossier gardé en retrait (conservation intermédiaire).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntermediaireDto {
    /// Code et libellé de la catégorie.
    pub categorie: String,
    pub categorie_libelle: String,
    pub objet_type: String,
    pub objet_id: Uuid,
    /// Nom de l'élève quand l'objet en est un.
    pub nom: Option<String>,
    pub depuis_le: DateTime<Utc>,
}

/// RGP-178 : remettre un dossier en usage courant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RendreReq {
    pub categorie: String,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub motif: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationMotifReq {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueGelReq {
    pub revue_le: NaiveDate,
}

// ───────────────────────────── Lots ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotDto {
    pub id: Uuid,
    pub categorie: String,
    pub libelle: String,
    /// `destruction`, `anonymisation` ou `versement`.
    pub sort: String,
    /// Ce que l'exécution fera, en clair.
    pub effet: String,
    /// `propose`, `en_relecture`, `a_viser`, `valide`, `vise`, `en_execution`, `execute` ou `annule`.
    pub etat: String,
    pub visa_exige: bool,
    pub validations_requises: i16,
    pub validations_faites: i64,
    pub deja_valide_par_moi: bool,
    pub objets: i64,
    pub objets_retires: i64,
    /// Objets mis à part pour un versement aux archives.
    pub objets_a_verser: i64,
    pub jour_de_reference: NaiveDate,
    pub visa: Option<VisaDto>,
    pub resultat: Option<LotResultatDto>,
    /// Pourquoi l'exécution n'est pas possible aujourd'hui.
    pub blocage: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisaDto {
    pub reference: String,
    pub date: NaiveDate,
    pub service: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotResultatDto {
    pub execute_le: DateTime<Utc>,
    pub detruits: i64,
    pub anonymises: i64,
    pub verses: i64,
    pub refuses: i64,
    /// Contrôle du lendemain : objets dont il reste une donnée. `None` : pas encore contrôlé.
    pub restants: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposerLotReq {
    pub categorie: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotObjetDto {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub libelle: String,
    /// Date qui a fait partir la durée (sortie, fin d'année…).
    pub depuis_le: NaiveDate,
    pub a_verser: bool,
}

/// Échantillon tiré au sort, le même à chaque ouverture.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotEchantillonDto {
    pub objets: Vec<LotObjetDto>,
    pub total: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetirerDuLotReq {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub motif: String,
}

/// Geste irréversible : mot de passe ou preuve de passkey.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmationReq {
    pub confirmation: String,
}

/// Fichier joint à un visa, une réquisition ou un accusé : PDF ou image, 10 Mo au plus.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceJointeReq {
    pub nom: String,
    pub contenu_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisaReq {
    pub reference: String,
    pub date: NaiveDate,
    pub service: String,
    pub piece: PieceJointeReq,
}

// ───────────────────────────── Archives ─────────────────────────────

/// Dossiers d'un lot à verser aux archives : à la main, ou selon un critère écrit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriArchivesReq {
    /// `aucun`, `tous`, `un_sur` (un dossier sur `pas`) ou `initiale` (noms qui commencent par une lettre donnée).
    pub critere: String,
    pub pas: Option<i32>,
    pub initiales: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersementDto {
    pub id: Uuid,
    pub libelle: String,
    pub service: String,
    /// `prepare`, `transmis`, `accuse` ou `annule`.
    pub etat: String,
    pub objets: i64,
    pub cree_le: DateTime<Utc>,
    pub transmis_le: Option<NaiveDate>,
    pub accuse_reference: Option<String>,
    pub accuse_le: Option<NaiveDate>,
    pub empreinte: String,
    pub taille_octets: i64,
}

/// Années closes dont la liste des élèves peut être versée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistreAnnuelDto {
    pub annee_id: Uuid,
    pub libelle: String,
    pub eleves: i64,
    pub verse: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivesDto {
    pub versements: Vec<VersementDto>,
    pub registres: Vec<RegistreAnnuelDto>,
    pub peut_verser: bool,
}

/// Exactement une source : un lot (ses dossiers mis à part) ou le registre d'une année.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparerVersementReq {
    pub lot_id: Option<Uuid>,
    pub annee_id: Option<Uuid>,
    pub service: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmettreVersementReq {
    pub le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccuserVersementReq {
    pub reference: String,
    pub le: NaiveDate,
    pub piece: Option<PieceJointeReq>,
}

// ───────────────────────────── Réquisitions ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequisitionDto {
    pub id: Uuid,
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub libelle: String,
    /// `recue` ou `close`.
    pub etat: String,
    pub remises: Vec<RequisitionRemiseDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequisitionRemiseDto {
    /// `extrait`, `papier` ou `autre`.
    pub nature: String,
    pub description: String,
    pub remis_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequisitionReq {
    pub reference: String,
    pub autorite: String,
    pub recue_le: NaiveDate,
    pub eleve_id: Uuid,
    pub piece: PieceJointeReq,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseRequisitionReq {
    pub nature: String,
    pub description: String,
}

// ───────────────────────────── Fin de contrat ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinContratPageDto {
    pub en_cours: Option<FinContratDto>,
    /// Ce qui empêcherait la suppression aujourd'hui (gel, réquisition, demande de droit ouverte).
    pub blocages: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinContratDto {
    pub contrat_termine_le: NaiveDate,
    pub suppression_prevue_le: NaiveDate,
    /// `annoncee`, `export_verifie` ou `suppression_approuvee`.
    pub etat: String,
    pub export_verifie: bool,
    pub archives_remises: bool,
    pub approbations: i64,
    pub approuve_par_moi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnoncerFinContratReq {
    pub contrat_termine_le: NaiveDate,
    pub suppression_prevue_le: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportVerifieReq {
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivesRemisesReq {
    pub remises_a: String,
    pub le: NaiveDate,
}

// ───────────────────────────── Plusieurs établissements ─────────────────────────────

/// Un établissement où la personne suit la protection des données : des nombres seulement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConformiteEtablissementDto {
    pub etablissement_id: Uuid,
    pub nom: String,
    pub courant: bool,
    pub points_bloquants: i64,
    pub demandes_ouvertes: i64,
    pub demandes_en_retard: i64,
    pub violations_ouvertes: i64,
    pub durees_non_validees: i64,
}

// ───────────────────────────── Comptes inactifs (éditeur) ─────────────────────────────

/// Comptes sans aucun rattachement depuis la durée retenue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComptesInactifsDto {
    pub mois: i32,
    pub prevenus: i64,
    pub a_prevenir: i64,
    pub a_anonymiser: i64,
    pub anonymises: i64,
}
