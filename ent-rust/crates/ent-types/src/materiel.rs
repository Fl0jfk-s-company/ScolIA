//! Socle 44 (matériel), lot M1 : formes des échanges `/materiel/*`. Aucun nom de personne : les prêts portent un identifiant.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BienDto {
    pub id: Uuid,
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    pub numero_serie: Option<String>,
    pub acquis_le: Option<NaiveDate>,
    pub lieu_libelle: Option<String>,
    /// `en_service`, `en_reparation`, `perdu` ou `reforme`.
    pub etat: String,
    pub version: i32,
    pub prete: bool,
    /// Réservable (lot M3).
    #[serde(default)]
    pub reservable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BienSaisieDto {
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    pub numero_serie: Option<String>,
    pub acquis_le: Option<NaiveDate>,
    pub lieu_libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretDto {
    pub id: Uuid,
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub eleve_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    /// Prêt à une classe (lot M3) : libellé de la classe et responsable nommé.
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub classe_libelle: Option<String>,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub retour_prevu: NaiveDate,
    pub retour_le: Option<NaiveDate>,
    pub etat_depart: Option<String>,
    pub etat_retour: Option<String>,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterventionDto {
    pub id: Uuid,
    pub bien_id: Option<Uuid>,
    pub lieu_libelle: Option<String>,
    /// `panne`, `besoin` ou `securite`.
    pub nature: String,
    /// `basse`, `normale` ou `haute`.
    pub urgence: String,
    pub description: String,
    /// `ouverte`, `en_cours`, `resolue` ou `refusee`.
    pub etat: String,
    pub version: i32,
    pub cree_le: DateTime<Utc>,
    pub mienne: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterventionSaisieDto {
    pub bien_id: Option<Uuid>,
    pub lieu_libelle: Option<String>,
    pub nature: String,
    pub urgence: Option<String>,
    pub description: String,
}

/// Un emprunteur possible (`GET /materiel/emprunteurs?q=`) : identifiant et nom d'usage seulement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmprunteurDto {
    /// `eleve` ou `agent`.
    pub genre: String,
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

/// Un bien réservable (lot M3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservableDto {
    pub id: Uuid,
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    pub lieu_libelle: Option<String>,
}

/// Une réservation (lot M3) ; `mienne` distingue celles de l'acteur, aucun nom de collègue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationDto {
    pub id: Uuid,
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub intitule: String,
    /// `confirmee` ou `annulee`.
    pub statut: String,
    pub version: i32,
    pub mienne: bool,
}

/// Saisie d'une réservation : heures murales de l'établissement (le serveur applique le fuseau).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservationSaisieDto {
    pub bien_id: Uuid,
    pub debut_locale: chrono::NaiveDateTime,
    pub fin_locale: chrono::NaiveDateTime,
    pub intitule: String,
}

/// Une ligne de l'import refusée (lot M4) ; la ligne 1 du fichier est l'en-tête.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErreurImportDto {
    pub ligne: usize,
    pub message: String,
}

/// Rapport d'import ou de simulation (lot M4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRapportDto {
    pub lignes_lues: usize,
    pub a_creer: usize,
    pub deja_presents: Vec<String>,
    pub erreurs: Vec<ErreurImportDto>,
    pub crees: usize,
}

/// Un inventaire par pointage (lot M4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventaireDto {
    pub id: Uuid,
    pub libelle: String,
    /// `ouvert` ou `clos`.
    pub statut: String,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub attendus: i64,
    pub pointes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointageDto {
    pub etiquette: String,
    pub libelle: String,
    pub deja: bool,
    pub a_examiner: bool,
}

/// Une étiquette à imprimer ; `code` est le contenu du code lu au scan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtiquetteDto {
    pub etiquette: String,
    pub libelle: String,
    pub lieu_libelle: Option<String>,
    pub code: String,
}

/// Parc d'une catégorie (lot M5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParcCategorieDto {
    pub categorie: String,
    pub total: i64,
    pub en_service: i64,
    pub en_reparation: i64,
    pub perdus: i64,
    pub reformes: i64,
    pub prets_ouverts: i64,
    pub anciens: i64,
}

/// Tableau de bord de la direction (lot M5) : des comptes, jamais un nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauDto {
    pub parc: Vec<ParcCategorieDto>,
    pub prets_en_retard: i64,
    pub interventions_ouvertes: i64,
    pub interventions_urgentes: i64,
    pub reservations_a_venir: i64,
    pub restitutions_a_faire: i64,
    pub age_ancien_annees: i32,
}
