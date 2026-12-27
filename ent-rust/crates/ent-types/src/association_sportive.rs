//! Socle 43, lot PS4 : association sportive (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md`). Routes
//! `ent-api/src/association_sportive.rs`. Aucune logique métier, aucune donnée de santé.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Ce que le compte peut faire dans l'association sportive.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AccesAsDto {
    /// Gérer adhésions, équipes et cotisation.
    pub gestion: bool,
    /// Lire toutes les équipes.
    pub lecture: bool,
    /// Encadrant d'au moins une équipe de la saison.
    pub encadrant: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaisonAsDto {
    /// Année civile de la rentrée (2026 pour 2026-2027).
    pub saison: i16,
    /// Cotisation demandée ; donnée seulement, l'encaissement reste au module finances.
    pub cotisation_centimes: Option<i32>,
    /// Réglage : l'adhésion d'un mineur exige l'accord des deux titulaires (défaut : un seul).
    #[serde(default)]
    pub deux_titulaires: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReglageAsBody {
    pub deux_titulaires: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CotisationAsBody {
    #[serde(default)]
    pub cotisation_centimes: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdhesionAsDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
    pub saison: i16,
    /// `attente_autorisation`, `valide`, `retiree`.
    pub etat: String,
    pub cotisation_centimes: Option<i32>,
    pub autorisee_le: Option<NaiveDate>,
    pub autorisation_source: Option<String>,
}

/// `POST /association-sportive/adhesions` (gestion).
#[derive(Clone, Debug, Deserialize)]
pub struct AdhererAsBody {
    pub eleve_id: Uuid,
    /// Date de l'autorisation reçue sur papier ; absente = en attente.
    #[serde(default)]
    pub autorisee_le: Option<NaiveDate>,
    /// `secretariat` ou `majeur`.
    #[serde(default)]
    pub autorisation_source: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AutoriserAsBody {
    pub autorisee_le: NaiveDate,
    pub autorisation_source: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreerEquipeAsBody {
    pub code: String,
    pub libelle: String,
    pub sport: String,
    /// `benjamins`, `minimes`, `cadets`, `juniors_seniors`, `mixte`.
    pub categorie: String,
    #[serde(default)]
    pub encadrant_agent_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauAsDto {
    pub id: Uuid,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub lieu: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreerCreneauAsBody {
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub lieu: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EquipeAsDto {
    pub id: Uuid,
    pub saison: i16,
    pub code: String,
    pub libelle: String,
    pub sport: String,
    pub categorie: String,
    pub encadrant_agent_id: Option<Uuid>,
    pub membres: i64,
    pub creneaux: Vec<CreneauAsDto>,
    /// Le compte peut composer l'équipe, convoquer et saisir.
    pub modifiable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MembreAsDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AjouterMembreAsBody {
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreerRencontreAsBody {
    /// `entrainement`, `rencontre`, `competition`.
    pub genre: String,
    /// `unss`, `interne`, `amical`, `autre`.
    pub cadre: String,
    /// `district`, `departemental`, `academique`, `national`.
    #[serde(default)]
    pub niveau: Option<String>,
    pub libelle: String,
    pub lieu: String,
    pub jour: NaiveDate,
    pub heure_rdv: NaiveTime,
    #[serde(default)]
    pub heure_retour: Option<NaiveTime>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RencontreAsDto {
    pub id: Uuid,
    pub equipe_id: Uuid,
    pub equipe_libelle: String,
    pub genre: String,
    pub cadre: String,
    pub niveau: Option<String>,
    pub libelle: String,
    pub lieu: String,
    pub jour: NaiveDate,
    pub heure_rdv: NaiveTime,
    pub heure_retour: Option<NaiveTime>,
    /// `prevue`, `annulee`, `terminee`.
    pub etat: String,
    pub resultat: Option<String>,
    pub classement: Option<i16>,
    pub convoques: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LigneConvocationAsBody {
    pub eleve_id: Uuid,
    /// `participant` (défaut) ou `officiel` (jeune arbitre, jeune juge).
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConvoquerAsBody {
    pub eleves: Vec<LigneConvocationAsBody>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefusConvocationAsDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
    /// `non_membre`, `adhesion_non_valide`, `non_apte`, `deja_convoque`.
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatConvocationAsDto {
    pub convoques: i64,
    pub refus: Vec<RefusConvocationAsDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConvocationAsDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
    pub role: String,
    pub reponse: Option<String>,
    pub presence: Option<String>,
    pub performance: Option<String>,
    pub rang: Option<i16>,
    /// `apte`, `adaptee` ou `non_apte` au jour de la rencontre ; jamais de motif. Absent hors encadrement.
    #[serde(default)]
    pub aptitude: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LignePresenceAsBody {
    pub eleve_id: Uuid,
    /// `present`, `absent`, `excuse`.
    pub presence: String,
    #[serde(default)]
    pub performance: Option<String>,
    #[serde(default)]
    pub rang: Option<i16>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PresencesAsBody {
    pub presences: Vec<LignePresenceAsBody>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ResultatRencontreAsBody {
    #[serde(default)]
    pub resultat: Option<String>,
    #[serde(default)]
    pub classement: Option<i16>,
}

/// Une convocation vue par la famille ou l'élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaConvocationAsDto {
    pub id: Uuid,
    pub libelle: String,
    pub equipe_libelle: String,
    pub genre: String,
    pub lieu: String,
    pub jour: NaiveDate,
    pub heure_rdv: NaiveTime,
    pub heure_retour: Option<NaiveTime>,
    pub etat: String,
    pub role: String,
    pub reponse: Option<String>,
    pub presence: Option<String>,
    pub performance: Option<String>,
    pub rang: Option<i16>,
    pub resultat: Option<String>,
    pub classement: Option<i16>,
    /// La réponse est encore possible (rencontre prévue, à venir).
    pub repondable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonEleveAsDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub adhesion: Option<AdhesionAsDto>,
    /// Ce compte peut donner l'autorisation (titulaire de l'autorité parentale, ou élève majeur).
    pub peut_autoriser: bool,
    /// Ce compte a déjà donné son accord ; celui de l'autre titulaire est attendu.
    #[serde(default)]
    pub deja_autorise: bool,
    pub convocations: Vec<MaConvocationAsDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MesAsDto {
    pub saison: i16,
    pub cotisation_centimes: Option<i32>,
    pub eleves: Vec<MonEleveAsDto>,
}

/// `POST /association-sportive/mes/adhesions` et `…/mes/adhesions/retrait`.
#[derive(Clone, Debug, Deserialize)]
pub struct MonAdhesionAsBody {
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReponseConvocationAsBody {
    /// `confirme` ou `indisponible`.
    pub reponse: String,
}
