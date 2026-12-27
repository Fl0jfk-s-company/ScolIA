//! Personnels (socle 6, lot P10) : visites d'une journée (PRS-125) et accès de secours (PRS-120).
//! Routes `ent-api/src/personnels_temporaires.rs`. Aucune logique métier.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cahier_c8::{CoursRefDto, EntreeInspectionDto, TravailInspectionDto};

/// Natures d'une visite.
pub const NATURES_VISITE: [&str; 4] = ["inspection", "formation", "tutelle_externe", "controle"];
/// Ce qu'une visite peut lire, et rien d'autre (R-P8).
pub const LECTURES_VISITE: [&str; 4] = ["cahier", "progression", "edt", "liste_classe"];
/// Une journée, prolongeable à cinq.
pub const VISITE_JOURS_MAX: i64 = 5;
/// Durée la plus longue d'un accès de secours, en heures.
pub const SECOURS_HEURES_MAX: i64 = 48;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirVisiteBody {
    /// Fiche du visiteur dans l'établissement.
    pub agent_id: Uuid,
    pub nature: String,
    /// Enseignant visité : il est prévenu dès l'ouverture.
    pub agent_concerne_id: Uuid,
    /// Cours ouverts ; vide : tous les cours de l'enseignant visité.
    #[serde(default)]
    pub cours_ids: Vec<Uuid>,
    pub lectures: Vec<String>,
    /// Jour de la visite.
    pub jour: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisiteDto {
    pub id: Uuid,
    pub visiteur: String,
    /// Le visiteur peut-il déjà se connecter ? Sinon il faut l'inviter depuis sa fiche.
    pub visiteur_a_un_compte: bool,
    pub visiteur_agent_id: Uuid,
    pub nature: String,
    pub enseignant: String,
    pub cours: Vec<CoursRefDto>,
    pub lectures: Vec<String>,
    pub jour_du: NaiveDate,
    pub jour_au: NaiveDate,
    /// `a_venir`, `actif`, `termine` ou `revoque`.
    pub etat: String,
    pub prolongeable: bool,
    pub nb_lectures: i64,
}

/// Une lecture faite par le visiteur : visible de la direction et de l'enseignant visité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisiteLectureDto {
    pub le: DateTime<Utc>,
    pub lecture: String,
    pub cours: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceVisiteDto {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle: Option<String>,
    /// `prevue`, `annulee`, `remplacee`…
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeVisiteDto {
    pub progression: String,
    pub titre: String,
    pub notions: String,
    pub duree_seances: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveVisiteDto {
    pub nom: String,
    pub prenom: String,
}

/// Contenu d'une lecture : une seule liste est remplie, celle de la lecture demandée.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContenuVisiteDto {
    pub lecture: String,
    #[serde(default)]
    pub entrees: Vec<EntreeInspectionDto>,
    #[serde(default)]
    pub travaux: Vec<TravailInspectionDto>,
    #[serde(default)]
    pub etapes: Vec<EtapeVisiteDto>,
    #[serde(default)]
    pub seances: Vec<SeanceVisiteDto>,
    #[serde(default)]
    pub eleves: Vec<EleveVisiteDto>,
}

/// Accès de secours possible ou ouvert pour un agent qui a perdu sa passkey.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecoursEtatDto {
    /// Une récupération est en cours et aucun accès de secours n'a encore servi pour elle.
    pub possible: bool,
    pub ouvert_jusqu_au: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvrirSecoursBody {
    /// 1 à 48.
    pub heures: i64,
    /// Mot de passe de la personne qui ouvre, ou preuve par passkey.
    pub current_password: String,
}

/// Le code n'est rendu qu'ici, une seule fois.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecoursOuvertDto {
    pub code: String,
    pub expire_le: DateTime<Utc>,
}

/// Accès hors du droit commun encore ouverts, montrés dans la revue des accès (R-P23).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecoursOuvertLigneDto {
    pub agent_id: Option<Uuid>,
    pub personne: String,
    pub expire_le: DateTime<Utc>,
}
