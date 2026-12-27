//! Socle 44, lots RM10 et RM12 : formes des échanges `/materiel/pilotage/*`. Aucun montant, aucun nom d'élève dans les
//! indicateurs ni dans la déclaration CFC.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicateurCopiesDto {
    /// Premier jour du mois.
    pub mois: NaiveDate,
    pub site: String,
    pub couleur: bool,
    pub demandes: i64,
    pub copies: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicateurDemandesDto {
    pub urgence: String,
    pub ouvertes: i64,
    /// Au-delà du délai cible (haute 2 j, normale 10 j, basse 30 j).
    pub en_depassement: i64,
    /// Sur les douze derniers mois.
    pub jours_moyens_resolution: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicateursDto {
    pub cles_dehors: i64,
    pub cles_en_retard: i64,
    pub casiers_actifs: i64,
    pub casiers_occupes: i64,
    pub controles_echus: i64,
    pub prescriptions_echues: i64,
    pub dangers_ouverts: i64,
    pub demandes: Vec<IndicateurDemandesDto>,
    /// Année scolaire courante.
    pub copies: Vec<IndicateurCopiesDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcCompteurDto {
    /// Classe ou groupe.
    pub libelle: String,
    /// Pages d'œuvres protégées reçues par élève depuis la rentrée.
    pub pages_par_eleve: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcPeriodeDto {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub effectif_declare: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcTableauDto {
    pub tranche_pages: i16,
    pub compteurs: Vec<CfcCompteurDto>,
    /// Extraits imprimés pour des demandes sans classe ni groupe : absents du compteur par élève.
    pub extraits_sans_classe: i64,
    pub periodes: Vec<CfcPeriodeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcReglageDto {
    pub tranche_pages: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcPeriodeSaisieDto {
    /// La période dure quatre semaines à partir de ce jour.
    pub du: NaiveDate,
    pub effectif_declare: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcOeuvreDto {
    /// Renseigné pour une ligne ajoutée à la main par la personne connectée (retirable).
    pub ligne_id: Option<Uuid>,
    pub genre: String,
    pub titre: String,
    pub auteur: Option<String>,
    pub editeur: Option<String>,
    pub pages_copiees: i32,
    pub exemplaires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcMesOeuvresDto {
    /// Période dans laquelle la personne peut compléter (jusqu'à 14 jours après sa fin).
    pub periode: Option<CfcPeriodeDto>,
    pub oeuvres: Vec<CfcOeuvreDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcLigneSaisieDto {
    pub genre: String,
    pub titre: String,
    pub auteur: Option<String>,
    pub editeur: Option<String>,
    pub pages_copiees: i32,
    pub exemplaires: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfcExportDto {
    pub nom_fichier: String,
    pub csv: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DonneesSectionDto {
    pub titre: String,
    pub lignes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DonneesPersonneDto {
    pub sections: Vec<DonneesSectionDto>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeDto {
    /// `false` tant que l'établissement n'a pas enregistré ses durées : rien ne peut être supprimé.
    #[serde(default)]
    pub active: bool,
    /// Prêts (matériel et clés) dont la durée de conservation est dépassée.
    pub prets: i64,
    pub casiers: i64,
    pub reservations: i64,
}

impl PurgeDto {
    pub fn total(&self) -> i64 {
        self.prets + self.casiers + self.reservations
    }
}

/// Durées de conservation de l'établissement, en mois (conception 44 §21.3, à confirmer avec le DPO). Les quatre
/// dernières sont enregistrées mais n'entraînent encore aucune suppression automatique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationDto {
    pub prets_mois: i16,
    pub prets_factures_mois: i16,
    pub cles_mois: i16,
    pub casiers_mois: i16,
    pub reservations_mois: i16,
    pub conventions_mois: i16,
    pub interventions_mois: i16,
    pub securite_mois: i16,
}

impl Default for ConservationDto {
    fn default() -> Self {
        Self {
            prets_mois: 12,
            prets_factures_mois: 60,
            cles_mois: 12,
            casiers_mois: 12,
            reservations_mois: 12,
            conventions_mois: 60,
            interventions_mois: 36,
            securite_mois: 120,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationEtatDto {
    pub enregistree: bool,
    /// La personne connectée peut enregistrer les durées (et supprimer).
    pub modifiable: bool,
    pub durees: ConservationDto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeConfirmationDto {
    /// Total annoncé par l'aperçu : la purge est refusée s'il a changé.
    pub total_attendu: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsultationDto {
    pub quand: DateTime<Utc>,
    pub qui: String,
    pub objet: String,
    pub detail: Option<String>,
}
