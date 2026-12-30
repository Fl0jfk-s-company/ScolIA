//! Publications de l'établissement (socle 17, lots AN1a et AN1b) : brouillon, aperçu, publication, retrait, fil du
//! destinataire. JSON des structures d'`ent-db::publications` (champs inconnus ignorés). Aucune logique métier.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un critère d'audience : `sens` = `inclure` | `exclure`, `type` = `etablissement` | `niveau` | `classe` | `groupe`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CritereAudienceDto {
    pub sens: String,
    #[serde(rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub cible_id: Option<Uuid>,
}

/// `GET /publications`, `GET /publications/{id}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationDto {
    pub id: Uuid,
    pub nature: String,
    pub statut: String,
    #[serde(default)]
    pub rubrique: Option<String>,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    pub public_vise: String,
    pub importance: String,
    #[serde(default)]
    pub justification_importance: Option<String>,
    pub version: i32,
    pub auteur_user_id: Uuid,
    #[serde(default)]
    pub criteres: Vec<CritereAudienceDto>,
    pub cree_le: DateTime<Utc>,
    #[serde(default)]
    pub publiee_le: Option<DateTime<Utc>>,
    pub nb_destinataires: i64,
    pub nb_lues: i64,
    /// AN1b : cycle de vie (programmation, renvoi, épingle, affichage, second regard).
    #[serde(default)]
    pub programmee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub reconfirmation_requise: bool,
    #[serde(default)]
    pub renvoi_commentaire: Option<String>,
    #[serde(default)]
    pub epinglee_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub affichage_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub validee: bool,
    /// AN3 : suivi (prise de connaissance demandée, information due, relances déjà faites).
    #[serde(default)]
    pub prise_connaissance_requise: bool,
    #[serde(default)]
    pub prise_connaissance_echeance: Option<NaiveDate>,
    #[serde(default)]
    pub information_due: bool,
    #[serde(default)]
    pub nb_relances: i16,
}

/// `POST /publications`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvellePublicationBody {
    pub nature: String,
    #[serde(default)]
    pub rubrique: Option<String>,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    pub public_vise: String,
    pub importance: String,
    #[serde(default)]
    pub justification_importance: Option<String>,
    pub criteres: Vec<CritereAudienceDto>,
}

/// `POST /publications/{id}/apercu` : ce qui partirait, et l'empreinte à renvoyer à la publication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuPublicationDto {
    pub publication_id: Uuid,
    pub nb_eleves: usize,
    pub nb_destinataires: usize,
    pub nb_eleves_sans_destinataire: usize,
    pub empreinte: String,
}

/// `POST /publications/{id}/publier`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmationPublicationBody {
    pub empreinte: String,
    pub nb_destinataires: usize,
}

/// `GET /publications/fil` : une publication telle que la voit son destinataire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationFilDto {
    pub id: Uuid,
    pub nature: String,
    pub importance: String,
    #[serde(default)]
    pub version: i32,
    #[serde(default)]
    pub epinglee: bool,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    #[serde(default)]
    pub publiee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub lue: bool,
    /// AN3 : prise de connaissance demandée, faite pour cette version, échéance.
    #[serde(default)]
    pub prise_requise: bool,
    #[serde(default)]
    pub prise_faite: bool,
    #[serde(default)]
    pub prise_echeance: Option<NaiveDate>,
    /// Note de service parue pendant une absence de la personne (ANN-175).
    #[serde(default)]
    pub pendant_absence: bool,
}

/// `GET /publications/rubriques`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RubriquePublicationDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub ordre: i16,
    pub actif: bool,
}

/// `POST /publications/{id}/programmer` : l'aperçu confirmé et l'heure d'envoi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationBody {
    pub quand: DateTime<Utc>,
    pub empreinte: String,
    pub nb_destinataires: usize,
}

/// `POST /publications/{id}/corriger` : `type_correction` = `forme` | `fond`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionBody {
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    pub type_correction: String,
    pub motif: String,
}

/// Une version du texte (`GET /publications/{id}/historique`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionPublicationDto {
    pub numero: i32,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    #[serde(default)]
    pub type_correction: Option<String>,
    #[serde(default)]
    pub motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    pub courante: bool,
}

/// Un acte du journal (jamais d'identifiant de personne à l'écran).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActePublicationDto {
    pub acte: String,
    #[serde(default)]
    pub motif: Option<String>,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoriquePublicationDto {
    pub versions: Vec<VersionPublicationDto>,
    pub actes: Vec<ActePublicationDto>,
}

// ───────────── Suivi de lecture, prise de connaissance, relances (AN3) ─────────────

/// `PUT /publications/{id}/suivi-reglages`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesSuiviBody {
    pub prise_connaissance_requise: bool,
    #[serde(default)]
    pub prise_connaissance_echeance: Option<NaiveDate>,
    pub information_due: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviClasseDto {
    pub classe: String,
    pub nb_eleves: i64,
    pub touches: i64,
    pub pleinement: i64,
    pub non_touches: i64,
}

/// Un élève dont la famille n'est pas touchée : le nom de l'élève, jamais celui d'un parent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveNonToucheDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub joignable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneSansPriseDto {
    pub user_id: Uuid,
    pub nom: String,
}

/// `GET /publications/{id}/suivi`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviPublicationDto {
    pub publication_id: Uuid,
    pub titre: String,
    pub statut: String,
    pub version: i32,
    pub public_vise: String,
    /// `familles` ou `personnels`.
    pub mode: String,
    pub prise_requise: bool,
    #[serde(default)]
    pub prise_echeance: Option<NaiveDate>,
    pub nb_comptes: i64,
    pub nb_comptes_lus: i64,
    pub nb_comptes_prise: i64,
    pub nb_eleves: i64,
    pub touches: i64,
    pub pleinement: i64,
    pub non_touches: i64,
    pub nb_relances: i16,
    pub relances_max: i16,
    pub relance_possible: bool,
    #[serde(default)]
    pub relance_refus: Option<String>,
    pub canal_alternatif_propose: bool,
    #[serde(default)]
    pub classes: Vec<SuiviClasseDto>,
    #[serde(default)]
    pub non_touches_liste: Vec<EleveNonToucheDto>,
    #[serde(default)]
    pub sans_prise: Vec<PersonneSansPriseDto>,
    #[serde(default)]
    pub preuve_disponible: bool,
}

/// `POST /publications/{id}/relance/apercu`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuRelanceDto {
    pub publication_id: Uuid,
    pub numero: i16,
    pub relances_max: i16,
    pub nb_destinataires: usize,
    pub nb_eleves: usize,
    pub empreinte: String,
}

/// `POST /publications/{id}/relance`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceFaiteDto {
    pub publication_id: Uuid,
    pub numero: i16,
    pub relances_restantes: i16,
    pub nb_destinataires: usize,
}

/// `POST /publications/{id}/prise-de-connaissance`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriseConnaissanceDto {
    pub publication_id: Uuid,
    pub version: i32,
    pub pris_le: DateTime<Utc>,
}

/// `GET /publications/familles-non-touchees`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilleNonToucheeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub nb_informations_non_lues: i64,
}

// ───────────── AN2b et AN6 ─────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationValidationDto {
    pub id: Uuid,
    pub rubrique: String,
    pub user_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonnelChoixDto {
    pub user_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationsValidationDto {
    pub delegations: Vec<DelegationValidationDto>,
    pub personnels: Vec<PersonnelChoixDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleDelegationBody {
    pub rubrique: String,
    pub user_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetAttentionDto {
    pub seuil: i64,
    pub nb_destinataires: usize,
    pub nb_au_dela: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatLettreDto {
    pub id: Uuid,
    pub titre: String,
    pub publiee_le: DateTime<Utc>,
    pub public_vise: String,
    pub tout_public: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblerLettreBody {
    pub titre: String,
    #[serde(default)]
    pub editorial: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub publications: Vec<Uuid>,
    pub public_vise: String,
    pub criteres: Vec<CritereAudienceDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeHebdoDto {
    pub recevoir: bool,
}
