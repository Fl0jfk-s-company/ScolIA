//! Ateliers à inscription (socle 10, lot T14 : EDT-209, EDT-210). Mêmes noms de champs que `ent-db`.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une campagne (un cycle d'ateliers). États : `brouillon`, `ouverte`, `close`, `repartie`, `publiee`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneAtelierDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_voeux: i16,
    pub obligatoire: bool,
    pub etat: String,
    /// Graine du tirage (personnel seulement).
    #[serde(default)]
    pub graine: Option<i64>,
    #[serde(default)]
    pub publiee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtelierDto {
    pub id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub description: Option<String>,
    pub capacite: i16,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub salle: Option<String>,
    #[serde(default)]
    pub cours_id: Option<Uuid>,
    #[serde(default)]
    pub intervenant_user_id: Option<Uuid>,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    /// Personnel seulement (0 pour les familles) : places prises et premiers vœux.
    #[serde(default)]
    pub places_prises: i64,
    #[serde(default)]
    pub premiers_voeux: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscritAtelierDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Ateliers demandés, dans l'ordre des vœux.
    #[serde(default)]
    pub voeux: Vec<Uuid>,
    #[serde(default)]
    pub atelier_id: Option<Uuid>,
    #[serde(default)]
    pub rang: Option<i16>,
    #[serde(default)]
    pub manuel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailCampagneAtelierDto {
    pub campagne: CampagneAtelierDto,
    pub ateliers: Vec<AtelierDto>,
    pub inscrits: Vec<InscritAtelierDto>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRepartitionDto {
    pub affectes: i64,
    pub premier_voeu: i64,
    pub sans_atelier: i64,
}

/// Une campagne vue par l'élève ou sa famille.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaCampagneAtelierDto {
    pub campagne: CampagneAtelierDto,
    pub ateliers: Vec<AtelierDto>,
    #[serde(default)]
    pub voeux: Vec<Uuid>,
    /// Renseigné seulement après publication.
    #[serde(default)]
    pub atelier_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleCampagneAtelierBody {
    pub annee_id: Uuid,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub nb_voeux: i16,
    #[serde(default)]
    pub obligatoire: bool,
    #[serde(default)]
    pub classe_ids: Vec<Uuid>,
    #[serde(default)]
    pub groupe_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelAtelierBody {
    pub libelle: String,
    #[serde(default)]
    pub description: Option<String>,
    pub capacite: i16,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub cours_id: Option<Uuid>,
    #[serde(default)]
    pub intervenant_user_id: Option<Uuid>,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoeuxAtelierBody {
    /// Obligatoire pour un responsable ; ignoré pour un élève (le sien).
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    /// Ateliers dans l'ordre de préférence ; vide : retirer ses vœux.
    #[serde(default)]
    pub atelier_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectationAtelierBody {
    pub eleve_id: Uuid,
    /// `None` : retirer l'élève de son atelier.
    #[serde(default)]
    pub atelier_id: Option<Uuid>,
}
