//! Discipline (socle 13, lot D2) : punitions, retenues. JSON des structures d'`ent-db::discipline_d2` (champs inconnus
//! ignorés, codes en chaînes). Aucune logique métier : les natures admises, la règle du préavis, le motif écrit pour la
//! famille et les transitions d'état restent au serveur.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Type de punition du règlement intérieur (la nature est fixée par ScolIA, le libellé est celui de l'établissement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypePunitionDto {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub duree_defaut_minutes: Option<i16>,
    pub actif: bool,
    #[serde(default)]
    pub ordre: i16,
}

/// Un élève puni et le motif écrit pour sa famille (propre à chaque élève).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveMotifBody {
    pub eleve_id: Uuid,
    pub motif_famille: String,
}

/// `POST /discipline/punitions` : une punition **par élève**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DonnerPunitionsBody {
    pub type_id: Uuid,
    pub eleves: Vec<EleveMotifBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motif_interne: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echeance: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duree_minutes: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incident_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionDonneeDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub fait_constate: bool,
    pub etat: String,
    #[serde(default)]
    pub alertes_motif_interne: Vec<String>,
}

/// Une punition vue par le personnel qui a à en connaître (champs facultatifs retirés selon le lecteur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub nature: String,
    pub incident_id: Option<Uuid>,
    pub motif_famille: Option<String>,
    pub motif_interne: Option<String>,
    pub travail: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub duree_minutes: Option<i16>,
    pub donnee_par: Option<Uuid>,
    pub donnee_le: DateTime<Utc>,
    #[serde(default)]
    pub fait_constate: bool,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub seance_id: Option<Uuid>,
    pub seance_debut: Option<DateTime<Utc>>,
    pub seance_fin: Option<DateTime<Utc>>,
    pub seance_lieu: Option<String>,
}

/// Une punition à suivre par la vie scolaire : retenue manquée ou jamais planifiée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PunitionASuivreDto {
    pub punition_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub etat: String,
    pub donnee_le: DateTime<Utc>,
    pub derniere_presence: Option<String>,
}

/// Une séance de retenue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceRetenueDto {
    pub id: Uuid,
    pub gabarit_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub affectes: i64,
    pub etat: String,
}

/// Une ligne de la liste du surveillant : **sans motif ni donneur** (R-DS5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneListeRetenueDto {
    pub affectation_id: Uuid,
    pub punition_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub travail: Option<String>,
    pub duree_minutes: Option<i16>,
    pub presence: Option<String>,
    pub travail_rendu: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeRetenueDto {
    pub seance: SeanceRetenueDto,
    pub lignes: Vec<LigneListeRetenueDto>,
}

/// Pointage d'un élève à l'appel de retenue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointageBody {
    pub punition_id: Uuid,
    pub presence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travail_rendu: Option<bool>,
}

/// Résultat de l'annulation d'une séance : familles prévenues en une fois.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanReportDto {
    #[serde(default)]
    pub reportees: Vec<Uuid>,
    #[serde(default)]
    pub a_replanifier: Vec<Uuid>,
}
