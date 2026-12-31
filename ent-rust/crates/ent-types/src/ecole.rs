//! Socle 50 (premier degré) : contrat des routes `/ecoles/*`. Types partagés par `ent-api` et le frontend ;
//! aucune logique métier.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Jours de classe d'une école.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoursEcoleDto {
    pub lun: bool,
    pub mar: bool,
    pub mer: bool,
    pub jeu: bool,
    pub ven: bool,
    pub sam: bool,
    pub dim: bool,
}

/// Profil d'une école (`GET /ecoles`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoleProfilDto {
    pub id: Uuid,
    pub site_id: Uuid,
    /// `maternelle`, `elementaire` ou `primaire`.
    pub type_ecole: String,
    pub uai_ecole: Option<String>,
    pub directeur_user_id: Option<Uuid>,
    pub jours: JoursEcoleDto,
    pub seuil_signalement: i16,
    /// `civil` ou `glissant`.
    pub mois_signalement: String,
    /// Heures au-delà desquelles un appel non clôturé est signalé en retard.
    #[serde(default)]
    pub heure_limite_matin: Option<NaiveTime>,
    #[serde(default)]
    pub heure_limite_apres_midi: Option<NaiveTime>,
    /// Prévenir des appels en retard.
    #[serde(default)]
    pub alerte_appel_retard: Option<bool>,
}

/// Une ligne de l'appel d'une demi-journée (`GET /ecoles/appels/{id}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAppelEcoleDto {
    pub eleve_id: Uuid,
    /// `present`, `absent` ou `retard`.
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    /// Motif codé (`inconnu` par défaut).
    pub motif: String,
}

/// Appel d'une classe pour une demi-journée : lignes saisies et élèves attendus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelEcoleDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    /// `matin` ou `apres_midi`.
    pub demi_journee: String,
    pub cloture: bool,
    pub lignes: Vec<LigneAppelEcoleDto>,
    pub attendus: Vec<Uuid>,
    /// Élèves en sortie scolaire sur la demi-journée : ils ne sont pas absents (socle 42).
    #[serde(default)]
    pub en_sortie: Vec<Uuid>,
    /// Élèves remis à une personne pendant la demi-journée (socle 14).
    #[serde(default)]
    pub departs: Vec<DepartEcoleDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartEcoleDto {
    pub eleve_id: Uuid,
    pub heure: NaiveTime,
    /// `sortie_anticipee`, `rendez_vous`, `maladie_famille` ou `autre`.
    pub motif: String,
}

/// Une demi-journée d'appel vue par la famille (`GET /ecoles/famille/appels/{eleve}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelFamilleDto {
    pub jour: NaiveDate,
    pub demi_journee: String,
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: String,
}

/// Ligne envoyée à `POST /ecoles/appels/{id}/lignes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAppelEcoleSaisieDto {
    pub eleve_id: Uuid,
    pub statut: String,
    pub heure_arrivee: Option<NaiveTime>,
    pub motif: Option<String>,
}

/// Entrée du cahier journal (`GET /ecoles/classes/{classe}/cahier-journal/{jour}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntreeCahierJournalDto {
    pub rang: i16,
    /// `matin` ou `apres_midi`.
    pub demi_journee: String,
    pub domaine: String,
    pub contenu: String,
}

/// Entrée envoyée en écriture (le rang suit l'ordre d'envoi).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntreeCahierJournalSaisieDto {
    pub demi_journee: String,
    pub domaine: String,
    pub contenu: String,
}

/// Page du cahier journal d'une classe pour un jour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCahierJournalDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    pub visee: bool,
    pub entrees: Vec<EntreeCahierJournalDto>,
    #[serde(default)]
    pub peut_viser: bool,
}

/// Position d'un élève dans un domaine du livret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionLivretDto {
    pub domaine: String,
    /// `non_atteints`, `partiellement_atteints`, `atteints` ou `depasses`.
    pub maitrise: String,
}

/// Livret d'un élève pour une période.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivretPeriodeDto {
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub periode: String,
    pub domaines_attendus: Vec<String>,
    pub positions: Vec<PositionLivretDto>,
    pub appreciation: Option<String>,
    pub vise: bool,
    #[serde(default)]
    pub peut_viser: bool,
}

/// Une période visée du livret, telle que la famille la lit : des libellés, aucun identifiant d'agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivretFamilleDto {
    pub annee: String,
    pub periode: String,
    pub vise_le: chrono::NaiveDate,
    pub domaines: Vec<LigneLivretFamilleDto>,
    pub appreciation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneLivretFamilleDto {
    pub domaine: String,
    pub maitrise: String,
}

/// Anomalie d'un export ONDE (aucune identité).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieOndeDto {
    pub ligne: usize,
    pub code: String,
}

/// Export ONDE d'une école.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOndeDto {
    pub version: String,
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_lignes: usize,
    pub anomalies: Vec<AnomalieOndeDto>,
    pub csv: String,
    #[serde(default)]
    pub effectifs_niveaux: Vec<(String, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiveauEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub niveau_id: Option<Uuid>,
}

/// Liste à destination de la commune.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeCommuneDto {
    pub version: String,
    pub au: NaiveDate,
    pub nb_lignes: usize,
    pub csv: String,
}

/// Membre de l'équipe d'une classe (`GET /ecoles/classes/{classe}/equipe`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreEquipeClasseDto {
    pub id: Uuid,
    /// Compte de la personne.
    pub user_id: Uuid,
    /// Nom à afficher ; absent si l'identité est restreinte (le nom se lit alors à l'annuaire du personnel).
    #[serde(default)]
    pub nom: Option<String>,
    /// `titulaire`, `remplacant`, `decloisonne`, `decharge` ou `atsem`.
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Corps de `POST /ecoles/classes/{classe}/equipe`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreEquipeSaisiDto {
    pub user_id: Uuid,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Profil d'école envoyé à `POST /ecoles` (crée ou remplace le profil du site).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoleProfilSaisiDto {
    pub site_id: Uuid,
    pub type_ecole: String,
    pub uai_ecole: Option<String>,
    pub directeur_user_id: Option<Uuid>,
    pub jours: JoursEcoleDto,
    pub seuil_signalement: Option<i16>,
    pub mois_signalement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_limite_matin: Option<NaiveTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_limite_apres_midi: Option<NaiveTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alerte_appel_retard: Option<bool>,
}

/// Niveau posé sur une classe d'école (`GET /classes/{classe}/niveaux-ecole`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseNiveauDto {
    pub niveau_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub cycle: Option<i16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableauEcolesDto {
    pub jour: NaiveDate,
    pub ecoles: Vec<EcoleTableauDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcoleTableauDto {
    pub site_id: Uuid,
    pub nom: String,
    pub seuil: i16,
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
    /// Motif quand l'école n'a pas classe ce jour-là.
    pub sans_classe: Option<String>,
    pub classes: Vec<ClasseTableauDto>,
    /// Élèves dont les absences sans motif légitime atteignent le seuil sur la période.
    pub alertes: Vec<AlerteEleveDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClasseTableauDto {
    pub classe_id: Uuid,
    pub libelle: String,
    pub effectif: i64,
    /// `fait`, `en_cours`, `a_faire`, `en_retard` ou `sans_classe`.
    pub matin: String,
    pub apres_midi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlerteEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: String,
    pub demi_journees: i64,
}

/// Convention de liste communale d'une école (`/ecoles/commune/{site}/convention`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionCommuneDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    pub site_id: Uuid,
    pub libelle: String,
    pub avec_naissance: bool,
    pub avec_regime: bool,
    #[serde(default)]
    pub avec_cantine: bool,
    #[serde(default)]
    pub avec_periscolaire: bool,
    pub actif: bool,
}

/// Une classe de l'ATSEM : prénoms et noms, rien d'autre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseAtsemDto {
    pub classe_id: Uuid,
    pub libelle: String,
    pub eleves: Vec<EleveAtsemDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveAtsemDto {
    pub prenom: String,
    pub nom: String,
}

/// Un élève et la possibilité de le montrer sur une photo de classe (droit à l'image, fil de la classe).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElevePhotoClasseDto {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub autorise: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoClasseDto {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub legende: String,
    pub publiee_le: chrono::DateTime<chrono::Utc>,
    /// Faux quand une autorisation a été retirée depuis : la photo n'est plus montrée aux familles.
    pub visible_familles: bool,
}

/// Dépôt d'une photo de classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoClasseSaisieDto {
    pub legende: String,
    pub mime_type: String,
    pub contenu_base64: String,
    /// Élèves reconnaissables.
    pub eleves: Vec<Uuid>,
    /// Aucun autre enfant n'est reconnaissable.
    pub attestation: bool,
}
