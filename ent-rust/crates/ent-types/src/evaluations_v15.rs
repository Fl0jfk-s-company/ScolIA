//! Évaluations, lot V15 « secrétariat des bulletins » (socle 21, EVA-244 à EVA-255). Compile pour `wasm32` (aucune
//! dépendance serveur).
//!
//! Principes :
//! * **les destinataires sont calculés à la publication** (R-V47), pas à la génération, puis figés ; toute production
//!   manuelle (lot d'impression, duplicata, dossier de transfert) **relit les droits à l'instant** (R-V39) ;
//! * **une restriction ne se motive jamais à l'écran du secrétariat** (EVA-244, R-N51) : un code et une conduite à
//!   tenir, ni fondement, ni motif, ni consigne détaillée ;
//! * **jamais deux responsables de foyers différents dans une enveloppe** (R-27) ; une fratrie d'un même destinataire
//!   part dans une seule enveloppe ;
//! * **à un tiers, l'état civil** (R-V36) et jamais la rubrique « accompagnements » (R-V37).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Codes bloquants du contrôle avant publication (liste fermée, identique à la contrainte de la base).
pub const BLOQUANTS: [&str; 5] = [
    "bulletin_absent",
    "sans_moyenne",
    "destinataire_sans_canal",
    "aucun_destinataire",
    "restriction_non_rattachee",
];
/// Codes d'avertissement du contrôle avant publication.
pub const AVERTISSEMENTS: [&str; 3] =
    ["appreciation_vide", "texte_trop_long", "prenom_autre_eleve"];

/// Lancer le contrôle avant publication d'une classe pour une période (EVA-246).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlerBulletinsBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneControleDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    /// `bloquant` ou `avertissement`.
    pub gravite: String,
    pub code: String,
    /// Libellé lisible du code (jamais un motif de protection).
    pub libelle: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleBulletinsDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub nb_eleves: u32,
    pub nb_bloquants: u32,
    pub nb_avertissements: u32,
    pub realise_le: DateTime<Utc>,
    pub lignes: Vec<LigneControleDto>,
}

/// Programmer la mise en ligne des bulletins d'une classe (EVA-247). Le contrôle cité doit être sans bloquant et
/// postérieur à la dernière génération.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammerPublicationBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub controle_id: Uuid,
    pub publier_a: DateTime<Utc>,
    #[serde(default)]
    pub remise_main_propre_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerProgrammationBody {
    pub motif: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub publier_a: DateTime<Utc>,
    pub remise_main_propre_le: Option<NaiveDate>,
    /// `programmee`, `executee`, `annulee` ou `echouee`.
    pub statut: String,
    pub executee_le: Option<DateTime<Utc>>,
    pub nb_publies: Option<u32>,
    pub echec_code: Option<String>,
}

/// Rapport d'un passage du publieur programmé.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportProgrammationsDto {
    pub executees: u32,
    pub echouees: u32,
    pub bulletins_publies: u32,
}

/// Produire un lot d'impression (EVA-248) ou le renvoi de la seule version rectifiée (EVA-249).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProduireLotBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    /// `initial` ou `rectificatif`.
    pub nature: String,
}

/// Relevés de notes d'une classe en un seul fichier (EVA-250).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProduireRelevesBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnveloppeDto {
    pub rang: u32,
    /// Noms des destinataires de l'enveloppe (un seul, ou les responsables d'un même foyer à la même adresse).
    pub destinataires: Vec<String>,
    pub adresse: String,
    /// « Prénom Nom (version n) » de chaque bulletin glissé dans l'enveloppe.
    pub bulletins: Vec<String>,
    pub pages: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotImpressionDto {
    pub id: Uuid,
    pub nature: String,
    pub nb_envois: u32,
    pub nb_bulletins: u32,
    pub nb_pages: u32,
    /// Destinataires papier figés à la publication qui ne le sont plus à l'impression : un nombre, jamais un nom.
    pub nb_ecartes: u32,
    /// Élèves en confidentialité renforcée non imprimés pour un tiers (secrétariat) : un nombre, jamais un nom ; leur
    /// envoi relève de la direction (contre-revue E2 c).
    #[serde(default)]
    pub nb_eleves_proteges: u32,
    pub enveloppes: Vec<EnveloppeDto>,
}

/// Qualité de qui demande un duplicata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicataBody {
    pub bulletin_id: Uuid,
    /// `responsable` (avec `personne_id`) ou `eleve`.
    pub demandeur_qualite: String,
    #[serde(default)]
    pub demandeur_personne_id: Option<Uuid>,
}

/// Ce que voit l'agent au guichet pour un élève (EVA-244) : qui peut recevoir un document, sans aucun motif.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestrictionPersonneDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub peut_recevoir: bool,
    /// Conduite à tenir, identique pour toute restriction (jamais le fondement ni le motif).
    pub bandeau: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuichetEleveDto {
    pub eleve_id: Uuid,
    pub personnes: Vec<RestrictionPersonneDto>,
    /// Une restriction vise une personne non identifiée dans le dossier : rien ne se remet sans la direction.
    pub restriction_non_rattachee: bool,
}

/// Recherche dans les archives des bulletins (EVA-252). Au moins un critère.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechercheArchivesBody {
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub naissance: Option<NaiveDate>,
    #[serde(default)]
    pub ine: Option<String>,
    #[serde(default)]
    pub annee_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulletinArchiveDto {
    pub bulletin_id: Uuid,
    pub periode_libelle: String,
    pub version: i32,
    pub publie_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveArchiveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub date_sortie: Option<NaiveDate>,
    pub bulletins: Vec<BulletinArchiveDto>,
}

/// Constituer le registre annuel d'une classe (EVA-254). `dua_ans` : 50 par défaut, 10 si l'établissement tient un
/// registre matricule complet (R-35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistreBody {
    pub annee_id: Uuid,
    pub classe_id: Uuid,
    #[serde(default)]
    pub dua_ans: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistreDto {
    pub id: Uuid,
    pub version: i32,
    pub nb_bulletins: u32,
    pub dua_ans: i32,
    pub conserver_jusqu_au: NaiveDate,
    pub empreinte: String,
}

/// Dossier de transfert d'un élève qui part (EVA-255) : rendu avec le fichier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransfertDto {
    pub id: Uuid,
    pub date_depart: NaiveDate,
    pub nb_bulletins: u32,
    pub empreinte: String,
}

/// BUL-208 : un destinataire en ligne qui n'a pas ouvert le bulletin publié.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonOuvertBulletinDto {
    pub bulletin_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    /// `responsable` ou `eleve`.
    pub qualite: String,
    pub destinataire: String,
    pub destinataire_user_id: Uuid,
    /// Jours écoulés depuis la publication.
    pub jours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonOuvertsBulletinsDto {
    pub lignes: Vec<NonOuvertBulletinDto>,
    /// Élèves à confidentialité renforcée : comptés, jamais nommés.
    pub masques: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceBulletinsDto {
    pub relances: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseBulletinBody {
    /// `responsable` ou `eleve`.
    pub qualite: String,
    /// Le destinataire servi ; absent : tous ceux de cette qualité. Des parents séparés se suivent chacun à part.
    #[serde(default)]
    pub user_id: Option<Uuid>,
    pub remis_le: chrono::NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjoutDestinatairesDto {
    pub ajoutes: u32,
}
