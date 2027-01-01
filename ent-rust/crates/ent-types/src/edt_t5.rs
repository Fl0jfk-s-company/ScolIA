//! Emploi du temps (socle 10, lot T5) : publication des versions (EDT-150 à EDT-156). Types JSON des routes
//! `ent-api/src/edt_t5.rs`, identiques à ceux d'`ent-db::edt_publication`. Aucune logique métier : les contrôles,
//! la date d'effet et les droits sont décidés par le serveur.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un contrôle qui a trouvé quelque chose : jamais un nom de personne, seulement des identifiants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleEdtDto {
    pub code: String,
    pub nombre: i64,
    #[serde(default)]
    pub cours: Vec<Uuid>,
    #[serde(default)]
    pub placements: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportControlesDto {
    pub version_id: Uuid,
    pub a_partir_du: NaiveDate,
    /// Empêchent la publication.
    #[serde(default)]
    pub bloquants: Vec<ControleEdtDto>,
    /// Signalés, n'empêchent pas.
    #[serde(default)]
    pub avertissements: Vec<ControleEdtDto>,
    pub empreinte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuPublicationDto {
    pub version_id: Uuid,
    #[serde(default)]
    pub effet_demande: Option<NaiveDate>,
    pub effet_reel: NaiveDate,
    #[serde(default)]
    pub decalee: bool,
    pub fin: NaiveDate,
    #[serde(default)]
    pub seances_creees: i64,
    #[serde(default)]
    pub seances_retirees: i64,
    #[serde(default)]
    pub seances_conservees: i64,
    #[serde(default)]
    pub seances_modifiees: i64,
    #[serde(default)]
    pub cours_touches: i64,
    #[serde(default)]
    pub classes_touchees: i64,
    #[serde(default)]
    pub intervenants_touches: i64,
    #[serde(default)]
    pub modifications_conservees: i64,
    #[serde(default)]
    pub modifications_a_revoir: i64,
    #[serde(default)]
    pub notifications_personnels: i64,
    #[serde(default)]
    pub notifications_familles: i64,
    #[serde(default)]
    pub deux_temps: bool,
    #[serde(default)]
    pub diffusion_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub controles: Option<RapportControlesDto>,
}

/// Corps de `POST /edt/versions/{id}/publier` (l'identifiant de la version vient du chemin).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CmdPublierDto {
    #[serde(default)]
    pub version_id: Uuid,
    #[serde(default)]
    pub a_partir_du: Option<NaiveDate>,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub deux_temps: Option<bool>,
    #[serde(default)]
    pub diffusion_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub provisoire: bool,
    #[serde(default)]
    pub forcer_effet_immediat: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatPublicationDto {
    pub version_id: Uuid,
    #[serde(default)]
    pub applique: bool,
    #[serde(default)]
    pub deja_fait: bool,
    #[serde(default)]
    pub bloquants: Vec<ControleEdtDto>,
    #[serde(default)]
    pub avertissements: Vec<ControleEdtDto>,
    #[serde(default)]
    pub effet: Option<NaiveDate>,
    #[serde(default)]
    pub decalee: bool,
    /// Publiée (réel basculé) ; sinon seulement annoncée aux personnels.
    #[serde(default)]
    pub diffusee: bool,
    #[serde(default)]
    pub diffusion_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub apercu: Option<ApercuPublicationDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitPublicationDto {
    pub id: Uuid,
    pub fait: String,
    #[serde(default)]
    pub date_effet: Option<NaiveDate>,
    #[serde(default)]
    pub diffusion_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub nb_creees: i32,
    #[serde(default)]
    pub nb_retirees: i32,
    #[serde(default)]
    pub nb_conservees: i32,
    #[serde(default)]
    pub nb_modifiees: i32,
    #[serde(default)]
    pub nb_modifications_conservees: i32,
    #[serde(default)]
    pub nb_avertissements: i32,
    #[serde(default)]
    pub forcage_motif: Option<String>,
    #[serde(default)]
    pub decalee: bool,
    pub par: Uuid,
    pub le: DateTime<Utc>,
}

/// Une version du plan d'emploi du temps et ce qui lui est arrivé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionHistoriqueDto {
    pub id: Uuid,
    pub libelle: String,
    /// `base` ou `temporaire`.
    pub nature: String,
    /// `brouillon`, `publiee`, `remplacee` ou `archivee`.
    pub etat: String,
    #[serde(default)]
    pub valable_du: Option<NaiveDate>,
    #[serde(default)]
    pub valable_au: Option<NaiveDate>,
    #[serde(default)]
    pub provisoire: bool,
    #[serde(default)]
    pub annoncee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub diffusion_familles_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub publiee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub remplace_version_id: Option<Uuid>,
    #[serde(default)]
    pub copie_de_version_id: Option<Uuid>,
    #[serde(default)]
    pub faits: Vec<FaitPublicationDto>,
}

/// Position lisible d'un placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionLisibleDto {
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub semaine_type: String,
    #[serde(default)]
    pub lieux: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferenceCoursDto {
    pub cours_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub intervenants: Vec<Uuid>,
    #[serde(default)]
    pub avant: Vec<PositionLisibleDto>,
    #[serde(default)]
    pub apres: Vec<PositionLisibleDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DifferencesVersionsDto {
    pub de: Uuid,
    pub vers: Uuid,
    #[serde(default)]
    pub ajoutes: Vec<DifferenceCoursDto>,
    #[serde(default)]
    pub retires: Vec<DifferenceCoursDto>,
    #[serde(default)]
    pub modifies: Vec<DifferenceCoursDto>,
    #[serde(default)]
    pub inchanges: i64,
    #[serde(default)]
    pub par_intervenant: Vec<(Uuid, i64)>,
    #[serde(default)]
    pub par_classe: Vec<(String, i64)>,
}

/// Signalement d'une erreur pendant l'annonce aux personnels (EDT-157).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalementEdtDto {
    pub id: Uuid,
    pub version_id: Uuid,
    pub auteur: String,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
    pub traite_le: Option<DateTime<Utc>>,
    pub reponse: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAnnonceDto {
    pub jour_semaine: i16,
    pub creneau_debut_code: Option<String>,
    pub duree_creneaux: Option<i16>,
    pub semaine_type: String,
    pub cours: String,
    pub public: String,
    pub salles: Option<String>,
}

/// Version annoncée et pas encore diffusée, vue par une personne : ses cours et ses signalements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnonceEdtDto {
    pub version_id: Uuid,
    pub libelle: String,
    pub effet: Option<NaiveDate>,
    pub lignes: Vec<LigneAnnonceDto>,
    pub signalements: Vec<SignalementEdtDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalerBody {
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraiterSignalementBody {
    #[serde(default)]
    pub reponse: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultatIndividuelleDto {
    pub id: Option<Uuid>,
    pub applique: bool,
    pub deja_fait: bool,
    pub conflits: Vec<ControleEdtDto>,
    pub effet: Option<NaiveDate>,
}
