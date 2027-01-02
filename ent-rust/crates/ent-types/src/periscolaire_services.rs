//! Socle 43, PS5 (transport adapté, export pour l'autorité organisatrice, alerte « dernier car »), PS9 (convention et
//! suivi du partenaire) et PS10 (covoiturage, fil d'information, indicateurs). Aucune logique métier.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /transports/adaptes`. Logistique seulement : aucun motif médical.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransportAdapteBody {
    pub eleve_id: Uuid,
    /// `region`, `departement`, `commune`, `etablissement`, `autre`.
    pub organisateur: String,
    /// `taxi`, `vehicule_adapte`, `famille_indemnisee`, `autre`.
    pub vehicule: String,
    #[serde(default)]
    pub transporteur: String,
    #[serde(default)]
    pub telephone: String,
    #[serde(default)]
    pub reference_decision: String,
    pub jours: Vec<i16>,
    #[serde(default)]
    pub heure_arrivee: Option<NaiveTime>,
    #[serde(default)]
    pub heure_depart: Option<NaiveTime>,
    #[serde(default)]
    pub fauteuil: bool,
    #[serde(default)]
    pub accompagnateur: bool,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransportAdapteDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub organisateur: String,
    pub vehicule: String,
    pub transporteur: String,
    pub telephone: String,
    pub reference_decision: String,
    pub jours: Vec<i16>,
    pub heure_arrivee: Option<NaiveTime>,
    pub heure_depart: Option<NaiveTime>,
    pub fauteuil: bool,
    pub accompagnateur: bool,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Un élève dont la journée finit après le dernier départ de son transport.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DernierCarDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub ligne_libelle: String,
    pub depart: NaiveTime,
    pub fin: NaiveTime,
    /// `cours` ou `activite`.
    pub source: String,
    pub famille_prevenue: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrevenirDernierCarBody {
    pub jour: NaiveDate,
    pub eleve_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrevenusDto {
    pub eleves: i32,
    pub familles_prevenues: i32,
}

/// Convention avec le partenaire d'une offre.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConventionBody {
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub signataire: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub signee_le: Option<NaiveDate>,
    #[serde(default)]
    pub assurance_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConventionDto {
    pub offre_id: Uuid,
    pub offre_titre: String,
    pub partenaire: String,
    pub reference: String,
    pub signataire: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub signee_le: Option<NaiveDate>,
    pub assurance_au: Option<NaiveDate>,
    /// `absente`, `a_signer`, `expiree`, `assurance_expiree`, `expire_bientot`, `a_jour`.
    pub etat: String,
}

/// Le code n'est rendu qu'une fois, à sa création.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccesPartenaireDto {
    pub code: String,
    pub expire_le: NaiveDate,
}

/// `POST /offres-partenaires-suivi` (sans session).
#[derive(Clone, Serialize, Deserialize)]
pub struct SuiviPartenaireBody {
    pub jeton: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuiviDateDto {
    pub titre: String,
    pub debut: chrono::DateTime<chrono::Utc>,
    pub annulee: bool,
    pub places: Option<i32>,
    pub inscrits: i64,
}

/// Ce que voit le partenaire : des nombres, aucun nom.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuiviPartenaireDto {
    pub titre: String,
    pub partenaire: String,
    pub places_max: Option<i32>,
    pub a_valider: i64,
    pub validees: i64,
    pub dates: Vec<SuiviDateDto>,
    pub expire_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnnonceCovoitBody {
    /// `propose` ou `cherche`.
    pub role: String,
    /// `aller`, `retour`, `aller_retour`.
    pub sens: String,
    pub jours: Vec<i16>,
    /// Quartier ou commune, jamais une adresse.
    pub zone: String,
    pub places: i16,
    /// Consentement explicite à être vu des autres familles participantes.
    pub consentement: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnnonceCovoitDto {
    pub id: Uuid,
    pub role: String,
    pub sens: String,
    pub jours: Vec<i16>,
    pub zone: String,
    pub places: i16,
    /// Ma demande sur cette annonce : `demande`, `accepte`, `refuse`.
    pub ma_demande: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactCovoitDto {
    pub id: Uuid,
    /// Vrai : reçue sur mon annonce ; faux : envoyée par moi.
    pub recue: bool,
    pub etat: String,
    pub zone: String,
    pub sens: String,
    pub jours: Vec<i16>,
    /// Présents seulement après accord.
    pub nom: Option<String>,
    pub courriel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CovoiturageDto {
    pub mon_annonce: Option<AnnonceCovoitDto>,
    /// Vide tant que je n'ai pas moi-même publié (réciprocité).
    pub annonces: Vec<AnnonceCovoitDto>,
    pub contacts: Vec<ContactCovoitDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReponseContactBody {
    pub accepter: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InfoServiceBody {
    /// `periscolaire` ou `transport`.
    pub service: String,
    pub titre: String,
    pub corps: String,
    pub jusquau: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InfoServiceDto {
    pub id: Uuid,
    pub service: String,
    pub titre: String,
    pub corps: String,
    pub jusquau: NaiveDate,
    pub publie_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicateursServicesDto {
    pub activites_ouvertes: i64,
    pub places_offertes: i64,
    pub inscrits: i64,
    pub en_attente: i64,
    pub seances_tenues: i64,
    pub seances_annulees: i64,
    /// Présents sur l'ensemble des présences saisies, en pour cent ; absent sans saisie.
    pub assiduite_pct: Option<i64>,
    pub abonnes_transport: i64,
    pub transports_adaptes: i64,
    pub avis_30_jours: i64,
    pub covoit_annonces: i64,
    pub covoit_accords: i64,
}

/// Fait d'une ligne de car : perturbation, élèves non montés, incident ou exercice d'évacuation. Aucun nom d'élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaitLigneDto {
    pub jour: chrono::NaiveDate,
    /// `perturbation`, `non_monte`, `incident` ou `exercice`.
    pub genre: String,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IncidentLigneBody {
    pub jour: chrono::NaiveDate,
    pub nature: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExerciceCarBody {
    pub jour: chrono::NaiveDate,
    pub eleves: i32,
    #[serde(default)]
    pub duree_secondes: Option<i32>,
    #[serde(default)]
    pub observations: String,
}

/// Compte du covoiturage qui republie ou sollicite beaucoup (30 derniers jours).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteCovoitARegarderDto {
    pub nom: String,
    pub annonces: i64,
    pub demandes: i64,
}
