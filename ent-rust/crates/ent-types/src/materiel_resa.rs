//! Socle 44, lot RM3 : formes des échanges `/materiel/resa*`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageResaDto {
    /// Retrait possible ce nombre de minutes avant le début de la réservation.
    pub retrait_avance_minutes: i32,
    /// La mise en place d'une salle est à faire ce nombre de jours avant.
    pub mise_en_place_jours: i16,
}

impl Default for ReglageResaDto {
    fn default() -> Self {
        Self {
            retrait_avance_minutes: 120,
            mise_en_place_jours: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResaDto {
    pub id: Uuid,
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub intitule: String,
    pub mienne: bool,
    pub vehicule: bool,
    pub retire: bool,
    pub rendu: bool,
    pub constat_retour: Option<String>,
    /// Bien hors service depuis la réservation : `en_reparation`, `perdu` ou `reforme`.
    pub conflit: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResaTableauDto {
    pub gerer: bool,
    pub reglage: ReglageResaDto,
    pub reservations: Vec<ResaDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetraitSaisieDto {
    pub etat_depart: Option<String>,
    /// Obligatoire pour un véhicule.
    pub km_depart: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenduSaisieDto {
    /// `bon`, `abime` ou `incomplet`.
    pub constat: String,
    pub observation: Option<String>,
    pub km_retour: Option<i32>,
    /// `accrochage`, `panne`, `infraction` ou `autre`.
    pub incident: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemplacementDto {
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemplacerDto {
    pub bien_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VehiculeSaisieDto {
    pub bien_id: Uuid,
    /// `permis_b` ou `permis_transport`.
    pub permis: String,
    pub assurance_jusqu_au: Option<NaiveDate>,
    pub controle_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarnetLigneDto {
    pub etiquette: String,
    pub le: DateTime<Utc>,
    pub conducteur: Option<String>,
    pub km_depart: i32,
    pub km_retour: Option<i32>,
    pub incident: Option<String>,
    pub observation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiseEnPlaceDto {
    pub reservation_id: Uuid,
    pub salle: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub consigne: String,
    pub effectif: Option<i32>,
    pub a_faire_le: NaiveDate,
    pub fait: bool,
    /// Demandes d'intervention ouvertes au nom de cette salle.
    pub interventions_ouvertes: i64,
}
