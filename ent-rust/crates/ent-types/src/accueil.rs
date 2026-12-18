//! Types JSON des routes `/accueil/visites*` du socle 14, lot AC0 « registre des visiteurs ».
//!
//! Aucune règle ici : le serveur décide (droits, bornes, anonymisation). Aucune donnée d'élève ; la pièce d'identité
//! n'est jamais conservée (R-AC2 : « vue » oui / non).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Arrivée d'un visiteur. L'heure d'arrivée est celle du serveur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisiteSaisieDto {
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub organisme: Option<String>,
    /// `rendez_vous`, `parent`, `candidat_famille`, `livraison`, `prestataire`, `intervenant`, `inspection`,
    /// `officiel`, `autre`.
    pub motif: String,
    /// Personne du personnel visitée (membre de l'établissement) ; au moins elle ou `service_visite`.
    #[serde(default)]
    pub visite_user_id: Option<Uuid>,
    #[serde(default)]
    pub service_visite: Option<String>,
    #[serde(default)]
    pub badge_numero: Option<String>,
    #[serde(default)]
    pub piece_verifiee: bool,
    #[serde(default)]
    pub nb_accompagnants: i16,
}

/// Départ : l'heure par défaut est celle du serveur ; une régularisation peut donner une heure entre l'arrivée et
/// maintenant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VisiteDepartDto {
    #[serde(default)]
    pub depart_a: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisiteDto {
    pub id: Uuid,
    /// Absents une fois la visite anonymisée (6 mois).
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub organisme: Option<String>,
    pub motif: String,
    #[serde(default)]
    pub visite_user_id: Option<Uuid>,
    #[serde(default)]
    pub service_visite: Option<String>,
    #[serde(default)]
    pub badge_numero: Option<String>,
    pub piece_verifiee: bool,
    pub nb_accompagnants: i16,
    pub arrivee_le: DateTime<Utc>,
    #[serde(default)]
    pub depart_le: Option<DateTime<Utc>>,
    pub anonymisee: bool,
}

/// Visiteurs actuellement dans l'établissement. Une visite ouverte depuis plus de 18 h n'est plus comptée « sur site » :
/// elle figure dans `depart_non_enregistre` (à régulariser par l'accueil).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisiteursPresentsDto {
    pub produite_le: DateTime<Utc>,
    /// Visiteurs plus accompagnants.
    pub personnes: i32,
    pub visites: Vec<VisiteDto>,
    pub depart_non_enregistre: Vec<VisiteDto>,
}

// ───────────────────────── AC2 : remise d'un élève à une personne ─────────────────────────

/// Une personne qui peut (ou ne doit pas) prendre l'élève. Jamais d'adresse ni de téléphone ici.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonneRemiseDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Relation avec l'élève (libellé du lien ou du contact) ; absente pour une personne interdite.
    #[serde(default)]
    pub relation: Option<String>,
}

/// Qui peut prendre l'élève aujourd'hui. Les interdictions sont rendues **sans motif ni fondement**.
/// `interdiction_sans_cible` : une interdiction sans personne identifiée est en vigueur, on ne peut pas vérifier qui est
/// à la porte : aucune remise (consigne : appeler la direction).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonnesAutoriseesDto {
    pub eleve_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub autorisees: Vec<PersonneRemiseDto>,
    pub interdites: Vec<PersonneRemiseDto>,
    pub interdiction_sans_cible: bool,
}

/// Remise d'un élève à une personne identifiée. `motif` : `fin_de_journee`, `sortie_anticipee`, `rendez_vous`,
/// `maladie_famille`, `autre`. La pièce d'identité doit avoir été vue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseSaisieDto {
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
    pub motif: String,
    pub piece_verifiee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
    /// `remis` ou `refuse`.
    pub issue: String,
    /// `autorisee`, `interdite`, `sans_cible`, `non_autorisee`.
    pub verdict: String,
    #[serde(default)]
    pub relation: Option<String>,
    pub motif: String,
    pub a: DateTime<Utc>,
}

// ───────────────────────── AC4 : mise en sûreté ─────────────────────────

/// Déclenchement d'une alerte (`incendie`, `intrusion`, `confinement`, `evacuation`, `autre`), réelle ou exercice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlerteSaisieDto {
    pub kind: String,
    #[serde(default)]
    pub exercice: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlerteDto {
    pub id: Uuid,
    pub kind: String,
    pub exercice: bool,
    pub declenchee_le: DateTime<Utc>,
    pub levee_le: Option<DateTime<Utc>>,
}

/// Pointage d'un élève pendant l'alerte : `en_securite` ou `manquant`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointageSaisieDto {
    pub eleve_id: Uuid,
    pub statut: String,
}

/// Qui est dans l'établissement pendant l'alerte : compteurs et identifiants seulement (aucun nom d'élève ici).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresentsAlerteDto {
    pub produite_le: DateTime<Utc>,
    pub alerte: AlerteDto,
    /// Élèves comptés présents ou en retard à l'appel du jour.
    pub eleves_en_classe: i32,
    /// Internes présents ou à chercher (port de l'internat).
    pub internes: i32,
    /// Visiteurs et accompagnants sur site (AC0).
    pub visiteurs: i32,
    pub en_securite: i32,
    /// Élèves comptés présents et pas encore pointés « en sécurité », ou pointés « manquant ».
    pub a_chercher: Vec<Uuid>,
}
