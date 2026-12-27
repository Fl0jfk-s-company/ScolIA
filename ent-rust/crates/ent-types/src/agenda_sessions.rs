//! Types JSON des routes `/agenda/sessions*` (socle 19, lot AG6 : sessions collectives à places limitées).
//! Aucune règle ici : le serveur décide des droits et de ce que chaque lecteur voit.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agenda::AudienceDto;

/// Natures d'une session : (code, libellé).
pub const NATURES_SESSION: &[(&str, &str)] = &[
    ("atelier", "Atelier"),
    ("information", "Réunion d'information"),
    ("portes_ouvertes", "Portes ouvertes"),
    ("forum", "Forum"),
    ("manifestation", "Manifestation"),
    ("autre", "Autre"),
];

/// Qui s'inscrit : (code, libellé).
pub const PUBLICS_SESSION: &[(&str, &str)] = &[
    ("familles", "Les familles inscrivent leur enfant"),
    ("eleves", "Les élèves s'inscrivent"),
    ("familles_et_eleves", "Familles ou élèves"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OptionLibelle {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionResume {
    pub id: Uuid,
    pub titre: String,
    pub nature: String,
    /// `brouillon`, `ouverte`, `close` ou `annulee`.
    pub statut: String,
    pub prochain_jour: Option<NaiveDate>,
    pub places_restantes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListeSessions {
    pub sessions: Vec<SessionResume>,
    pub peut_gerer: bool,
    /// Cibles proposées à l'organisateur (vides pour les autres).
    pub niveaux: Vec<OptionLibelle>,
    pub classes: Vec<OptionLibelle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleSession {
    pub titre: String,
    #[serde(default)]
    pub description: Option<String>,
    pub nature: String,
    pub qui: String,
    #[serde(default)]
    pub limite_le: Option<NaiveDate>,
    #[serde(default)]
    pub accompagnants_max: i16,
    pub audiences: Vec<AudienceDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouveauCreneau {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    #[serde(default)]
    pub lieu: Option<String>,
    pub capacite: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauSession {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub lieu: Option<String>,
    pub capacite: i32,
    /// Places prises (inscrits et leurs accompagnants).
    pub prises: i64,
    /// Longueur de la liste d'attente (organisateur seulement, 0 sinon).
    pub en_attente: i64,
    pub annule: bool,
    pub motif_annulation: Option<String>,
    pub passe: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveEligible {
    pub eleve_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InscriptionSession {
    pub id: Uuid,
    pub creneau_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    /// `inscrit` ou `attente`.
    pub statut: String,
    pub accompagnants: i16,
    pub presence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionDetail {
    pub id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub nature: String,
    pub qui: String,
    pub statut: String,
    pub limite_le: Option<NaiveDate>,
    pub accompagnants_max: i16,
    pub motif_annulation: Option<String>,
    pub je_gere: bool,
    /// Le lecteur peut inscrire un des élèves de `eleves` maintenant.
    pub je_peux_inscrire: bool,
    pub creneaux: Vec<CreneauSession>,
    pub eleves: Vec<EleveEligible>,
    pub inscriptions: Vec<InscriptionSession>,
    pub voeux: VoeuxSession,
}

/// Répartition par vœux d'une séance, vue par le lecteur.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VoeuxSession {
    /// La séance est prévue par vœux.
    pub par_voeux: bool,
    /// La répartition a été faite (l'inscription directe redevient possible sur les places restantes).
    pub repartie: bool,
    /// Le lecteur peut déposer ou modifier des vœux maintenant.
    pub je_peux_deposer: bool,
    /// Mes vœux, par élève (jamais ceux d'un autre responsable).
    pub mes_voeux: Vec<VoeuxEleve>,
    /// Élèves pour qui des vœux sont déposés (organisateur seulement, 0 sinon).
    pub nb_eleves: i64,
    /// Élèves dont les responsables ont classé différemment (organisateur seulement).
    #[serde(default)]
    pub desaccords: Vec<DesaccordVoeux>,
}

/// Des vœux différents pour un même élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesaccordVoeux {
    pub eleve_id: Uuid,
    pub eleve: String,
    /// De la plus récente (celle qui compte) à la plus ancienne.
    pub versions: Vec<VersionVoeux>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VersionVoeux {
    pub auteur: String,
    pub depose_le: DateTime<Utc>,
    pub creneaux: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuxEleve {
    pub eleve_id: Uuid,
    /// Créneaux du plus voulu au moins voulu.
    pub creneaux: Vec<Uuid>,
    pub accompagnants: i16,
}

/// Dépôt des vœux d'un élève : la liste remplace la précédente ; vide, elle les retire.
pub type SaisieVoeux = VoeuxEleve;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglageVoeux {
    pub par_voeux: bool,
}

/// Sans `confirmer` : aperçu. Pour confirmer, on renvoie l'empreinte de l'aperçu lu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DemandeRepartition {
    #[serde(default)]
    pub confirmer: bool,
    #[serde(default)]
    pub empreinte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApercuRepartition {
    pub empreinte: String,
    pub nb_places: usize,
    pub nb_premier_choix: usize,
    pub nb_sans_place: usize,
    /// Élèves dont deux responsables ont classé différemment : les vœux les plus récents comptent.
    pub nb_divergents: usize,
    pub nb_destinataires: usize,
    pub envoye: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivationLien {
    /// Durée de validité, 1 à 180 jours.
    pub jours: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EtatLienSession {
    /// `None` : aucun lien actif (éteint).
    pub expire_le: Option<chrono::DateTime<chrono::Utc>>,
}

/// L'adresse n'est donnée qu'une fois, à l'activation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LienSessionCree {
    pub chemin: String,
    pub expire_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JetonSeance {
    pub jeton: String,
}

/// Ce que montre la page publique : rien de nominatif, aucun identifiant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeancePublique {
    pub titre: String,
    pub description: Option<String>,
    pub creneaux: Vec<CreneauPublic>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauPublic {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub places_restantes: i64,
}

/// Envoi aux familles : `confirmer = false` donne seulement le nombre de destinataires.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OuvertureSession {
    #[serde(default)]
    pub confirmer: bool,
    #[serde(default)]
    pub nb_destinataires: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatEnvoi {
    pub nb_destinataires: usize,
    pub envoye: bool,
}

/// Annulation d'une session ou d'un créneau : motif public, puis confirmation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnnulationSession {
    pub motif: String,
    #[serde(default)]
    pub confirmer: bool,
    #[serde(default)]
    pub nb_destinataires: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessageSession {
    pub texte: String,
    #[serde(default)]
    pub presents_seulement: bool,
    #[serde(default)]
    pub confirmer: bool,
    #[serde(default)]
    pub nb_destinataires: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InscrireSession {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub accompagnants: i16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointageSession {
    pub inscription_id: Uuid,
    pub present: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointagesSession {
    pub pointages: Vec<PointageSession>,
}
