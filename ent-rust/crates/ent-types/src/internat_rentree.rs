//! Types JSON des routes `/internat/rentree/*` et `/internat/installation/*` du socle 41, palier I8 « Rentrée et
//! installation » : campagne d'installation (INT-220 à INT-224), vœux de cohabitation (INT-225), séparations demandées,
//! répartition proposée acceptée chambre par chambre (INT-108), reconduction des réinscrits (INT-226, CIT-43), capacité
//! réelle pour les inscriptions (INT-109), tableau de rentrée (INT-265), clôture d'année (INT-229).
//!
//! Aucune règle ici : le serveur décide (droits, qualité de titulaire, contraintes d'hébergement). Les créneaux vus d'une
//! famille ne portent aucune donnée personnelle (NI-45) ; un élève protégé (socle 2, E7) n'est jamais nommé à un tiers.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────── Campagne d'installation ─────────────────────────

/// Un jour d'ouverture de la campagne (heures murales de l'établissement).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InstallationJourDto {
    pub jour: NaiveDate,
    pub ouverture: NaiveTime,
    pub fermeture: NaiveTime,
}

/// Un créneau fermé (jour, heure murale de début).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CreneauRefDto {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
}

/// Configuration d'une campagne (INT-220) : crée ou remplace celle de l'année.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CampagneSaisieDto {
    pub annee_id: Uuid,
    pub titre: String,
    #[serde(default)]
    pub lieu: Option<String>,
    pub duree_creneau_min: i16,
    pub familles_par_creneau: i16,
    pub ouverte_du: NaiveDate,
    pub ouverte_au: NaiveDate,
    pub jours: Vec<InstallationJourDto>,
    #[serde(default)]
    pub creneaux_fermes: Vec<CreneauRefDto>,
}

/// Campagne telle que lue par le responsable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub titre: String,
    #[serde(default)]
    pub lieu: Option<String>,
    pub duree_creneau_min: i16,
    pub familles_par_creneau: i16,
    pub ouverte_du: NaiveDate,
    pub ouverte_au: NaiveDate,
    pub jours: Vec<InstallationJourDto>,
    pub creneaux_fermes: Vec<CreneauRefDto>,
    pub reservations_confirmees: i64,
}

/// Un créneau calculé, avec ses places restantes (aucune donnée personnelle, NI-45).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauDto {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub places: i16,
    pub restantes: i16,
}

/// Créneaux restants d'une campagne, vus d'une famille (INT-221).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauxDto {
    pub campagne_id: Uuid,
    pub titre: String,
    #[serde(default)]
    pub lieu: Option<String>,
    /// La fenêtre de réservation est ouverte aujourd'hui (jour de l'établissement).
    pub ouverte: bool,
    pub ouverte_du: NaiveDate,
    pub ouverte_au: NaiveDate,
    pub creneaux: Vec<CreneauDto>,
}

/// Réservation (INT-222) ou déplacement (INT-224) : le POST vaut confirmation (DI-07 : jamais de GET qui confirme).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReservationSaisieDto {
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    pub jour: NaiveDate,
    pub debut: NaiveTime,
}

/// Une réservation. `nom` / `prenom` absents pour un élève protégé lu par un tiers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReservationDto {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub statut: String,
    /// Réservation faite pour la famille par le responsable de l'internat.
    pub par_l_internat: bool,
    /// Réservation qu'elle remplace (déplacement).
    #[serde(default)]
    pub remplace_id: Option<Uuid>,
}

// ───────────────────────── Vœux et séparations ─────────────────────────

/// Vœux de cohabitation d'un interne pour une année (INT-225) : remplace les vœux actifs (trois au plus, par rang).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoeuxSaisieDto {
    pub annee_id: Uuid,
    pub eleve_id: Uuid,
    /// Élèves souhaités, du préféré au moins souhaité (trois au plus).
    pub avec: Vec<Uuid>,
}

/// Un vœu (lu du seul responsable de l'internat).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuDto {
    pub eleve_id: Uuid,
    pub avec_eleve_id: Uuid,
    pub rang: i16,
    /// Le vœu est réciproque (l'autre élève a demandé celui-ci).
    pub mutuel: bool,
}

/// Un camarade proposé à la famille pour un vœu : prénom et nom seulement, aucune autre donnée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CamaradeVoeuDto {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
}

/// Année scolaire proposée pour les vœux de cohabitation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnneeVoeuxDto {
    pub id: Uuid,
    pub libelle: String,
    pub courante: bool,
}

/// Ce que voit la famille pour les vœux de son enfant : les camarades de classe internes, et ses choix actuels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuxFamilleDto {
    pub camarades: Vec<CamaradeVoeuDto>,
    /// Élèves déjà choisis, du préféré au moins souhaité.
    pub choisis: Vec<Uuid>,
    /// Année à laquelle se rapportent les choix (celle demandée, sinon l'année courante).
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    /// Années proposées : une famille n'a pas accès au référentiel des années.
    #[serde(default)]
    pub annees: Vec<AnneeVoeuxDto>,
}

/// Une année de répartition ouverte aux vœux pour un enfant interne de la famille : l'identifiant que les routes
/// `/internat/rentree/voeux/famille` demandent (`GET` et `PUT`). Aucune donnée d'un autre élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuxAnneeFamilleDto {
    pub annee_id: Uuid,
    pub libelle: String,
    /// Jour de rentrée de l'année (début de l'année scolaire).
    pub rentree: NaiveDate,
    pub eleve_id: Uuid,
    pub prenom: String,
}

/// Séparation demandée pour la répartition d'une année (code seulement, jamais de motif).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeparationSaisieDto {
    pub annee_id: Uuid,
    pub eleve_a_id: Uuid,
    pub eleve_b_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeparationDto {
    pub id: Uuid,
    pub eleve_a_id: Uuid,
    pub eleve_b_id: Uuid,
}

// ───────────────────────── Répartition proposée ─────────────────────────

/// Besoins pris en compte par la répartition (sans motif : un aménagement du socle 35 n'est jamais lu ici).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RepartitionDemandeDto {
    pub annee_id: Uuid,
    /// Élèves à loger en chambre accessible (PMR).
    #[serde(default)]
    pub besoin_accessibilite: Vec<Uuid>,
}

/// Une place proposée : élève, lit, raisons codées (`voeu_mutuel`, `meme_niveau`, `accessibilite`, `public`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceProposeeDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub niveau: Option<String>,
    pub lit_id: Uuid,
    pub lit_numero: i16,
    pub raisons: Vec<String>,
}

/// Proposition pour une chambre (acceptée d'un geste, INT-108).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChambreProposeeDto {
    pub chambre_id: Uuid,
    pub chambre_code: String,
    pub public: String,
    pub accessible_pmr: bool,
    /// Occupants déjà affectés à la rentrée (reconduits, acceptations précédentes).
    pub deja_occupes: i64,
    pub places: Vec<PlaceProposeeDto>,
}

/// Un interne que la proposition ne loge pas, avec la raison codée (`sexe_inconnu`, `aucune_chambre_compatible`,
/// `capacite_epuisee`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NonPlaceDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    pub raison: String,
}

/// Répartition proposée (calcul déterministe, jamais stocké) : même entrée, même proposition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RepartitionDto {
    pub annee_id: Uuid,
    pub rentree: NaiveDate,
    pub chambres: Vec<ChambreProposeeDto>,
    pub non_places: Vec<NonPlaceDto>,
    /// Vœux mutuels satisfaits par la proposition, sur les vœux mutuels exprimés.
    pub voeux_mutuels_satisfaits: i64,
    pub voeux_mutuels: i64,
}

/// Une place acceptée (le serveur revérifie tout à l'acceptation).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaceAccepteeDto {
    pub eleve_id: Uuid,
    pub lit_id: Uuid,
    #[serde(default)]
    pub besoin_accessibilite: bool,
}

/// Acceptation d'une chambre de la proposition (INT-108) : tout ou rien.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AcceptationChambreDto {
    pub annee_id: Uuid,
    pub places: Vec<PlaceAccepteeDto>,
}

/// Résultat d'une acceptation ou d'une reconduction : affectations ouvertes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AffectationRentreeDto {
    pub affectation_id: Uuid,
    pub eleve_id: Uuid,
    pub chambre_id: Uuid,
    #[serde(default)]
    pub lit_id: Option<Uuid>,
    pub debut: NaiveDate,
}

// ───────────────────────── Reconduction ─────────────────────────

/// Un réinscrit interne qui peut retrouver son lit (CIT-43 : jamais automatique).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReconductibleDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    pub chambre_id: Uuid,
    pub chambre_code: String,
    #[serde(default)]
    pub lit_id: Option<Uuid>,
    #[serde(default)]
    pub lit_numero: Option<i16>,
    /// Le lit est encore libre à la rentrée (sinon la reconduction sera refusée : passer par la répartition).
    pub lit_libre: bool,
}

/// Reconduction confirmée explicitement (INT-226).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReconductionSaisieDto {
    pub annee_id: Uuid,
    pub eleve_id: Uuid,
    /// Confirmation explicite (S-4116 : aucune reconduction tacite).
    pub confirmer: bool,
    #[serde(default)]
    pub besoin_accessibilite: bool,
}

// ───────────────────────── Capacité, tableau de rentrée, clôture ─────────────────────────

/// Capacité réelle d'une unité d'hébergement à une date (INT-109) : `filles`, `garcons`, `pmr`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapaciteUniteDto {
    pub unite: String,
    pub lits_actifs: i64,
    pub lits_occupes: i64,
    pub lits_libres: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapaciteDto {
    pub date: NaiveDate,
    pub unites: Vec<CapaciteUniteDto>,
}

/// Une ligne du tableau de rentrée (INT-265) : ce qui est prêt pour chaque interne de l'année.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableauRentreeLigneDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nom: Option<String>,
    #[serde(default)]
    pub prenom: Option<String>,
    #[serde(default)]
    pub chambre_code: Option<String>,
    #[serde(default)]
    pub lit_numero: Option<i16>,
    #[serde(default)]
    pub installation: Option<CreneauRefDto>,
    pub voeux: i64,
    /// Interne de l'année précédente (réinscrit).
    pub reinscrit: bool,
    /// Logé seulement par une affectation de l'an dernier jamais close : pas encore reconduit (CIT-43, aucune
    /// reconduction tacite). La chambre affichée est l'ancienne ; la ligne ne compte pas dans `loges`.
    #[serde(default)]
    pub a_reconduire: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableauRentreeDto {
    pub annee_id: Uuid,
    pub rentree: NaiveDate,
    pub internes: i64,
    pub loges: i64,
    /// Internes logés seulement par une affectation de l'an dernier encore ouverte (voir `a_reconduire`).
    #[serde(default)]
    pub a_reconduire: i64,
    pub installations_reservees: i64,
    pub lignes: Vec<TableauRentreeLigneDto>,
}

/// Clôture d'année confirmée (INT-229).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClotureSaisieDto {
    pub annee_id: Uuid,
    pub confirmer: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClotureDto {
    pub annee_id: Uuid,
    pub fin: NaiveDate,
    pub affectations_closes: i32,
    pub sejours_resynchronises: i32,
    /// La clôture existait déjà (rejeu sans effet).
    pub deja_close: bool,
}

/// Ce que voit une famille pour un enfant interne : les créneaux restants de la campagne et sa réservation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InstallationFamilleDto {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub creneaux: CreneauxDto,
    #[serde(default)]
    pub reservation: Option<ReservationDto>,
}
