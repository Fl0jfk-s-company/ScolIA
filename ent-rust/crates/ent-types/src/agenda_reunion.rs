//! Types JSON des routes `/agenda/reunions*` (socle 19, lot AG7 : ordre du jour, convocation,
//! émargement, compte rendu, suites). Une réunion complète un événement de l'agenda (lot AG1).
//! Aucune règle ici : le serveur décide des droits et de ce que chaque lecteur voit.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agenda::NouvelEvenement;

/// Types de réunion : (code, libellé).
pub const TYPES_REUNION: &[(&str, &str)] = &[
    ("equipe", "Réunion d'équipe"),
    ("conseil_pedagogique", "Conseil pédagogique"),
    ("equipe_educative", "Équipe éducative"),
    ("parents", "Réunion avec les familles"),
    ("instance", "Instance"),
    ("autre", "Autre réunion"),
];

/// Natures d'un point d'ordre du jour : (code, libellé).
pub const NATURES_POINT: &[(&str, &str)] = &[
    ("information", "Information"),
    ("debat", "Débat"),
    ("vote", "Vote"),
];

/// États de présence : (code, libellé).
pub const ETATS_PRESENCE: &[(&str, &str)] = &[
    ("present", "Présent(e)"),
    ("retard", "En retard"),
    ("excuse", "Excusé(e)"),
    ("absent", "Absent(e)"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReunionResume {
    pub id: Uuid,
    pub evenement_id: Uuid,
    pub type_reunion: String,
    pub titre: String,
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    /// `preparation`, `convoquee`, `compte_rendu` (diffusé) ou `annulee`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuiteVue {
    pub id: Uuid,
    pub reunion_id: Uuid,
    pub titre_reunion: String,
    pub texte: String,
    pub responsable_nom: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub faite: bool,
    pub je_peux_cocher: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListeReunions {
    pub reunions: Vec<ReunionResume>,
    /// Suites non faites dont je suis responsable.
    pub mes_suites: Vec<SuiteVue>,
    pub peut_creer: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointVue {
    pub intitule: String,
    pub nature: String,
    pub rapporteur_user_id: Option<Uuid>,
    pub rapporteur_nom: Option<String>,
    pub duree_min: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaisiePoint {
    pub intitule: String,
    pub nature: String,
    #[serde(default)]
    pub rapporteur_user_id: Option<Uuid>,
    #[serde(default)]
    pub duree_min: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantReunion {
    pub user_id: Uuid,
    pub nom: Option<String>,
    /// `organisateur`, `invite` ou `famille`.
    pub role: String,
    pub reponse: String,
    pub presence: Option<String>,
    /// Heure de la signature par l'intéressé(e) (absente si la présence a été saisie par un tiers).
    pub emarge_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReunionDetail {
    pub id: Uuid,
    pub evenement_id: Uuid,
    pub type_reunion: String,
    pub titre: String,
    pub jour: NaiveDate,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub lieu: Option<String>,
    /// Statut de l'événement d'agenda (`brouillon`, `publie`, `annule`, `clos`).
    pub statut_evenement: String,
    pub motif_annulation: Option<String>,
    pub organisateur_nom: Option<String>,
    pub secretaire_nom: Option<String>,
    pub convoquee_le: Option<DateTime<Utc>>,
    /// Texte du compte rendu : brouillon pour ses rédacteurs, diffusé pour les participants.
    pub compte_rendu: Option<String>,
    pub compte_rendu_diffuse_le: Option<DateTime<Utc>>,
    pub version: i32,
    pub points: Vec<PointVue>,
    pub participants: Vec<ParticipantReunion>,
    pub suites: Vec<SuiteVue>,
    pub je_suis_organisateur: bool,
    /// Organisateur ou secrétaire de séance : ordre du jour, présences, compte rendu, suites.
    pub je_peux_rediger: bool,
    /// Je peux signer la feuille de présence maintenant.
    pub je_peux_emarger: bool,
    pub ma_presence: Option<String>,
    /// Personnes qui recevraient la convocation (à confirmer à l'écran).
    pub nb_destinataires: usize,
    /// Délai de convocation attendu pour ce type de réunion (absent : aucun).
    #[serde(default)]
    pub delai: Option<DelaiConvocation>,
    /// Convoqués qui n'ont pas répondu (rédacteurs seulement).
    #[serde(default)]
    pub sans_reponse: usize,
    #[serde(default)]
    pub relancee_le: Option<DateTime<Utc>>,
}

/// Le délai de convocation appliqué à une réunion (R-AG10), en jours calendaires.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelaiConvocation {
    pub jours: i16,
    pub urgence_jours: Option<i16>,
    /// Jours entre la convocation (ou aujourd'hui si elle n'est pas partie) et la réunion.
    pub jours_avant: i64,
    pub respecte: bool,
    /// Motif saisi quand la réunion a été convoquée en urgence.
    pub urgence_motif: Option<String>,
}

/// Réglage de l'établissement pour un type de réunion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelaiReunion {
    pub type_reunion: String,
    pub delai_jours: i16,
    #[serde(default)]
    pub urgence_jours: Option<i16>,
}

/// Création : soit un nouvel événement, soit un événement existant dont je suis l'organisateur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleReunion {
    #[serde(default)]
    pub evenement: Option<NouvelEvenement>,
    #[serde(default)]
    pub evenement_id: Option<Uuid>,
    pub type_reunion: String,
    #[serde(default)]
    pub secretaire_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrdreDuJour {
    pub version: i32,
    pub points: Vec<SaisiePoint>,
}

/// Confirmation d'envoi : le nombre de destinataires lu à l'écran.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemandeConvocation {
    pub nb_destinataires: usize,
    /// Sous le délai : motif de l'urgence, quand le type de réunion l'admet.
    #[serde(default)]
    pub urgence_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresenceSaisie {
    pub user_id: Uuid,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaisiePresences {
    pub presences: Vec<PresenceSaisie>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaisieCompteRendu {
    pub version: i32,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiffusionCompteRendu {
    pub version: i32,
    #[serde(default)]
    pub confirmer: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleSuite {
    pub texte: String,
    pub responsable_user_id: Uuid,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarquerSuite {
    pub faite: bool,
}
