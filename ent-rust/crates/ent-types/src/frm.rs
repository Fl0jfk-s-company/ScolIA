//! Types JSON du socle 18 (formulaires, moteur `/frm/*`), lots FO2 et FO3 : création par les personnels, versions,
//! publication, validation, réponse des familles et des élèves.
//!
//! Aucune règle ici : le serveur décide (droits `formulaires.*`, portée, seuil de validation, sensibilité, conditions, répondant
//! calculé). Ces types reflètent le JSON de `ent-api/src/formulaires_s18.rs`.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un formulaire dans une liste ou une fiche (`GET /frm`, `GET /frm/{id}`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmFormulaireDto {
    pub id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    /// `information`, `collecte` ou `mixte`.
    pub nature: String,
    pub unite: String,
    /// `nominatif`, `confidentiel` ou `anonyme`.
    pub confidentialite: String,
    /// `brouillon`, `soumis`, `publie`, `clos` ou `archive`.
    pub statut: String,
    pub modele_code: Option<String>,
    pub ouverture: Option<DateTime<Utc>>,
    pub echeance: Option<DateTime<Utc>>,
    pub relances: String,
    pub audience_nb: Option<i32>,
    pub auteur_user_id: Uuid,
    pub version_publiee: Option<i32>,
    pub brouillon: bool,
    pub cree_le: DateTime<Utc>,
}

/// Un modèle prêt (`GET /frm/modeles`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmModeleDto {
    pub code: String,
    pub titre: String,
    pub description: String,
    pub nature: String,
    pub unite: String,
}

/// Corps de `POST /frm`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct NouveauFrmBody {
    pub titre: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub nature: String,
    pub unite: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidentialite: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destinataire_confidentiel_user_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ouverture: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echeance: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relances: Option<String>,
}

/// Corps de `POST /frm/modeles/{code}`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DepuisModeleBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titre: Option<String>,
}

/// Corps de `POST /frm/{id}/reglages` : un champ absent reste inchangé.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ReglagesFrmBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ouverture: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echeance: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relances: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmOptionDto {
    pub id: Uuid,
    pub ordre: i32,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmConditionDto {
    pub id: Uuid,
    pub depend_de_question_id: Uuid,
    pub option_id: Uuid,
    /// `egal` ou `different`.
    pub operateur: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmQuestionDto {
    pub id: Uuid,
    pub section_id: Uuid,
    pub ordre: i32,
    #[serde(rename = "type")]
    pub type_question: String,
    pub libelle: String,
    pub aide: Option<String>,
    pub obligatoire: bool,
    pub sensibilite: String,
    pub min_nombre: Option<f64>,
    pub max_nombre: Option<f64>,
    pub longueur_max: Option<i32>,
    pub objet_accord_code: Option<String>,
    #[serde(default)]
    pub options: Vec<FrmOptionDto>,
    #[serde(default)]
    pub lignes: Vec<FrmOptionDto>,
    #[serde(default)]
    pub conditions: Vec<FrmConditionDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmSectionDto {
    pub id: Uuid,
    pub ordre: i32,
    pub titre: String,
    pub aide: Option<String>,
    #[serde(default)]
    pub questions: Vec<FrmQuestionDto>,
}

/// Structure d'une version (`GET /frm/{id}/structure`, `GET /frm/{id}/eleves/{eleve}`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FrmStructureDto {
    pub formulaire_id: Uuid,
    pub version_id: Uuid,
    pub numero: i32,
    pub publiee: bool,
    #[serde(default)]
    pub sections: Vec<FrmSectionDto>,
}

/// Corps de `POST /frm/{id}/sections`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct NouvelleSectionBody {
    pub titre: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aide: Option<String>,
}

/// Corps de `POST /frm/{id}/questions`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct NouvelleQuestionBody {
    pub section_id: Uuid,
    #[serde(rename = "type")]
    pub type_question: String,
    pub libelle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aide: Option<String>,
    pub obligatoire: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensibilite: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_nombre: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_nombre: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longueur_max: Option<i32>,
    pub options: Vec<String>,
    pub lignes: Vec<String>,
}

/// Corps de `POST /frm/{id}/conditions`.
#[derive(Clone, Debug, Serialize)]
pub struct NouvelleConditionBody {
    pub question_id: Uuid,
    pub depend_de_question_id: Uuid,
    pub option_id: Uuid,
    pub operateur: String,
}

/// Corps de `POST /frm/{id}/questions/{question}/libelle`.
#[derive(Clone, Debug, Serialize)]
pub struct LibelleFrmBody {
    pub libelle: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aide: Option<String>,
}

/// Une ligne d'audience (`PUT /frm/{id}/audience` prend la liste).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CritereFrm {
    /// `inclure` ou `exclure`.
    pub mode: String,
    /// `etablissement`, `niveau`, `classe`, `groupe` ou `eleve`.
    #[serde(rename = "type")]
    pub type_critere: String,
    #[serde(default)]
    pub cible_id: Option<Uuid>,
}

/// Aperçu en nombres : jamais de noms (les exclus sont fondus).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ApercuAudienceFrm {
    pub total: usize,
    pub exclus: usize,
    pub validation_requise: bool,
}

/// Corps de `POST /frm/{id}/publier` et `/valider`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct PublicationFrmBody {
    /// `forme` ou `fond` ; absent : `fond`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changement: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BilanPublicationFrm {
    pub formulaire_id: Uuid,
    pub version_numero: i32,
    /// `soumis` (en attente de validation) ou `publie`.
    pub statut: String,
    pub cibles: usize,
}

/// Un formulaire à traiter pour un élève (`GET /frm/a-repondre`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ARepondreFrm {
    pub formulaire_id: Uuid,
    pub titre: String,
    pub eleve_id: Uuid,
    pub echeance: Option<DateTime<Utc>>,
    pub deja_repondu: bool,
    /// Sondage anonyme : se répond sans élève, par `POST /frm/{id}/repondre-anonyme`.
    #[serde(default)]
    pub anonyme: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReponseLigneFrm {
    pub ligne_id: Uuid,
    pub option_id: Uuid,
}

/// Réponse à une question ; seuls les champs du type de la question sont lus par le serveur.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ValeurFrm {
    pub question_id: Uuid,
    pub option_ids: Vec<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nombre: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heure: Option<NaiveTime>,
    pub grille: Vec<ReponseLigneFrm>,
    pub classement: Vec<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirme: Option<bool>,
}

/// Corps de `POST /frm/{id}/repondre`.
#[derive(Clone, Debug, Serialize)]
pub struct ReponseFrmBody {
    pub eleve_id: Uuid,
    pub valeurs: Vec<ValeurFrm>,
    pub accords: Vec<serde_json::Value>,
}

/// Accusé de **sa** réponse.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecuReponseFrm {
    pub soumission_id: Uuid,
    pub version_numero: i32,
    pub remplace_une_reponse: bool,
    #[serde(default)]
    pub decisions: Vec<serde_json::Value>,
}

/// Un désaccord de famille ou d'objet sur un élève (`GET /accords/eleves/{id}/desaccords`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DesaccordFrm {
    pub id: Uuid,
    pub sujet_eleve_id: Uuid,
    /// `image`, `sortie` ou `general`.
    pub objet: String,
    pub objet_code: Option<String>,
    pub source: String,
    pub declare_le: DateTime<Utc>,
    pub leve_le: Option<DateTime<Utc>>,
    pub leve_motif: Option<String>,
}

/// Corps de `POST /accords/desaccords`.
#[derive(Clone, Debug, Serialize)]
pub struct DeclarerDesaccordBody {
    pub eleve_id: Uuid,
    pub objet: String,
}

/// Corps de `POST /accords/desaccords/{id}/lever` : la levée exige une pièce du dossier de l'élève et un motif.
#[derive(Clone, Debug, Serialize)]
pub struct LeverDesaccordBody {
    pub piece_document_id: Uuid,
    pub motif: String,
}

// ─── Sondages anonymes (FO4) et résultats (FO6) ──────────────────────────────────────────────────────────────

/// Corps de `POST /frm/{id}/repondre-anonyme` : aucune référence à un élève ni à une personne.
#[derive(Clone, Debug, Serialize)]
pub struct ReponseAnonymeBody {
    pub valeurs: Vec<ValeurFrm>,
}

/// Accusé d'une participation à un sondage anonyme.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecuAnonymeFrm {
    pub enregistre: bool,
    pub notice: String,
}

/// `GET /frm/{id}/anonymat` : notice, seuil, participation (jamais une réponse).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EtatAnonymatFrm {
    pub anonyme: bool,
    pub texte_libre: bool,
    pub seuil: i64,
    pub taille_lot: usize,
    pub notice: String,
    pub participants: i64,
    pub cibles: i64,
}

/// Une option d'un résultat ; `nombre` vaut `None` quand la cellule est masquée (sondage anonyme).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatOptionFrm {
    pub option_id: Uuid,
    pub libelle: String,
    pub nombre: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatLigneFrm {
    pub ligne_id: Uuid,
    pub libelle: String,
    pub options: Vec<ResultatOptionFrm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatQuestionFrm {
    pub question_id: Uuid,
    pub libelle: String,
    #[serde(rename = "type")]
    pub type_question: String,
    pub nb_reponses: Option<i64>,
    pub masque: bool,
    pub options: Vec<ResultatOptionFrm>,
    pub grille: Vec<ResultatLigneFrm>,
    pub moyenne: Option<f64>,
    pub textes: Vec<String>,
}

/// `GET /frm/{id}/resultats` et `GET /frm/{id}/resultats-publies`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatsFrm {
    pub formulaire_id: Uuid,
    pub titre: String,
    pub confidentialite: String,
    pub version_numero: i32,
    pub statut: String,
    pub cibles: i64,
    pub repondants: Option<i64>,
    pub seuil: Option<i64>,
    pub resultats_publies: bool,
    pub questions: Vec<ResultatQuestionFrm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CelluleVentilationFrm {
    pub groupe: String,
    pub repondants: i64,
    pub options: Vec<ResultatOptionFrm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VentilationFrm {
    pub question_id: Uuid,
    pub par: String,
    pub cellules: Vec<CelluleVentilationFrm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneSuiviFrm {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub a_repondu: bool,
    pub repondu_le: Option<NaiveDate>,
    pub canal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SuiviFrm {
    pub formulaire_id: Uuid,
    pub cibles: i64,
    pub repondus: i64,
    pub lignes: Vec<LigneSuiviFrm>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ExportFrm {
    pub nom_fichier: String,
    pub lignes: i32,
    pub contenu: String,
}

/// `GET /frm/resultats-publies`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatALireFrm {
    pub formulaire_id: Uuid,
    pub titre: String,
    pub publie_le: Option<DateTime<Utc>>,
}
