//! Le CDI comme lieu (socle 45, lot BIB6) : créneaux, fermetures, responsable présent, venues des élèves.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreneauCdiDto {
    pub id: Uuid,
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub jauge: i32,
    /// Les élèves peuvent y réserver leur place (CDI-195).
    #[serde(default = "oui")]
    pub reservable: bool,
}

fn oui() -> bool {
    true
}

/// CDI-195 : un créneau réservable, vu par l'élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceCdiDto {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub restantes: i32,
    /// Pourquoi je ne peux pas réserver.
    #[serde(default)]
    pub empechement: Option<String>,
    /// Ma venue sur ce créneau, s'il y en a une.
    #[serde(default)]
    pub ma_venue: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReserverPlaceDto {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauCreneauCdi {
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub jauge: i32,
    #[serde(default = "oui")]
    pub reservable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FermetureCdiDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub debut: Option<NaiveTime>,
    pub fin: Option<NaiveTime>,
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleFermetureCdi {
    pub jour: NaiveDate,
    pub debut: Option<NaiveTime>,
    pub fin: Option<NaiveTime>,
    pub motif: String,
}

/// « Je suis le responsable présent au CDI » : l'agent est celui de la session.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeclarerResponsableCdi {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VenueCdiDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    /// `envoi_vs`, `spontane` ou `reservation`.
    pub source: String,
    /// `attendu`, `present`, `parti` ou `annule`.
    pub statut: String,
    pub arrivee: Option<NaiveTime>,
    pub depart: Option<NaiveTime>,
}

/// Envoi d'un ou plusieurs élèves (vie scolaire), ou arrivée spontanée pointée au CDI.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleVenueCdi {
    pub eleve_ids: Vec<Uuid>,
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    /// Vrai : l'élève est déjà là (arrivée pointée) ; faux : il est envoyé et attendu.
    pub deja_la: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PointageVenueCdi {
    /// `arrivee`, `depart` ou `annulation`.
    pub geste: String,
    pub heure: NaiveTime,
}

/// La journée du CDI, lue par le documentaliste et la vie scolaire (et par l'alerte).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourneeCdiDto {
    pub jour: NaiveDate,
    pub creneaux: Vec<CreneauCdiDto>,
    pub fermetures: Vec<FermetureCdiDto>,
    pub responsables: Vec<ResponsableCdiDto>,
    pub venues: Vec<VenueCdiDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsableCdiDto {
    pub id: Uuid,
    pub nom: String,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

/// Constat de perte ou de dégradation (CDI-174), sans facturation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvellePerteCdi {
    pub code_barres: String,
    /// `perte` ou `degradation`.
    pub nature: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IssuePerteCdi {
    /// `remplace`, `retrouve`, `remise`, `sans_suite` ou `repare`.
    pub issue: String,
    #[serde(default)]
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerteCdiDto {
    pub id: Uuid,
    pub titre: String,
    pub code_barres: String,
    pub nature: String,
    pub note: String,
    pub constate_le: NaiveDate,
    /// Nom de l'emprunteur tant que le dossier est ouvert ; délié à la clôture (R-CDI2).
    pub emprunteur: Option<String>,
    pub issue: Option<String>,
    pub issue_motif: Option<String>,
    /// Somme réclamée : proposée d'après le barème, ajustable tant que le constat est ouvert. 0 : rien à réclamer.
    #[serde(default)]
    pub montant_centimes: Option<i32>,
    /// Référence du titre ou de la facture dans l'outil comptable (mode suivi).
    #[serde(default)]
    pub reference_externe: Option<String>,
}

/// CDI-181, CDI-284 : barème des pertes de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeCdiDto {
    /// Perte d'un exemplaire sans prix d'achat connu.
    pub forfait_perte_centimes: i32,
    /// Part du prix (ou du forfait) réclamée pour une dégradation.
    pub degradation_pourcent: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SommePerteCdiDto {
    pub montant_centimes: i32,
    #[serde(default)]
    pub reference_externe: String,
}

/// Passages d'un jour de semaine (1 = lundi) à une heure d'arrivée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseFrequentationDto {
    pub jour_semaine: i16,
    pub heure: i16,
    pub passages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrequentationCdiDto {
    pub passages: i64,
    /// Élèves distincts ; absent en dessous de cinq.
    pub eleves: Option<i64>,
    pub envoyes_par_la_vie_scolaire: i64,
    pub jours_ouverts: i64,
    pub cases: Vec<CaseFrequentationDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageNonArrivesDto {
    pub actif: bool,
    pub minutes: i16,
}
