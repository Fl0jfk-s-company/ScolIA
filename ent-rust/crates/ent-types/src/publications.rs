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
