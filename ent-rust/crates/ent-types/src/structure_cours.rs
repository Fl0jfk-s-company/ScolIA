//! Cours d'enseignement (socle 5, lot S4) : JSON des routes `/structure/cours*` d'`ent-api` (types serveur :
//! `ent-db::structure_cours`). Droits (`referentiel.lire`, `referentiel.gerer`) et validations côté serveur.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un cours : ce qui est enseigné à une classe ou à un groupe.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CoursDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    #[serde(default)]
    pub offre_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    /// Code de la classe ou du groupe.
    pub cible_code: String,
    #[serde(default)]
    pub heures_hebdo: Option<f64>,
    #[serde(default)]
    pub semaines: Option<String>,
    pub ouvert_le: NaiveDate,
    #[serde(default)]
    pub ferme_le: Option<NaiveDate>,
    /// `saisie`, `reprise`, `service`, `generation`.
    pub source: String,
    /// Reprise d'un service sans matière ni libellé : à revoir par la gestion.
    pub a_verifier: bool,
    pub nb_services: i64,
    /// Ouvert et sans aucun service.
    pub vacant: bool,
}

/// Un professeur d'un cours.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ServiceCoursDto {
    pub service_id: Uuid,
    pub prof_user_id: Uuid,
    pub professeur_principal: bool,
}

/// Détail d'un cours (`GET /structure/cours/{id}`, droit de gestion) : le cours et ses professeurs.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CoursDetailDto {
    #[serde(flatten)]
    pub cours: CoursDto,
    #[serde(default)]
    pub services: Vec<ServiceCoursDto>,
}

/// Réponse de la fermeture d'un cours.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CoursFermeDto {
    pub cours: CoursDto,
    /// Créneaux hebdomadaires qui visent encore ce cours (à reprendre au socle 10).
    pub creneaux_touches: i64,
}

/// État de la reprise des anciens services en cours.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct EtatRepriseDto {
    #[serde(default)]
    pub services: i64,
    #[serde(default)]
    pub services_avec_cours: i64,
    #[serde(default)]
    pub services_a_traiter: i64,
    #[serde(default)]
    pub cours: i64,
    #[serde(default)]
    pub cours_vacants: i64,
    #[serde(default)]
    pub cours_a_verifier: i64,
    #[serde(default)]
    pub creneaux: i64,
    #[serde(default)]
    pub creneaux_avec_service: i64,
    #[serde(default)]
    pub creneaux_sans_cours: i64,
    #[serde(default)]
    pub membres: i64,
    #[serde(default)]
    pub membres_sur_un_cours: i64,
}

/// Corps de `POST /structure/cours/{id}/services`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PourvoirCoursDto {
    pub prof_user_id: Uuid,
    pub professeur_principal: bool,
}

/// Corps de `POST /structure/cours/{id}/fermer`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FermerCoursDto {
    pub a_la_date: NaiveDate,
}

/// STR-56 : un cours que la génération créerait (ou trouve déjà).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoursAGenererDto {
    pub offre_id: Uuid,
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    /// Code de la classe ou du groupe.
    pub cible_code: String,
    pub heures_hebdo: Option<f64>,
    pub existe: bool,
}

/// STR-56 : aperçu ou résultat de la génération des cours.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RapportGenerationCoursDto {
    pub apercu: bool,
    pub cours: Vec<CoursAGenererDto>,
    pub crees: i64,
    pub deja_presents: i64,
    /// Offres sans aucun public : cibles de niveau à renseigner ou groupes à créer.
    pub offres_sans_public: Vec<String>,
}

/// STR-58 : une barrette à définir.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlignementSaisieDto {
    pub annee_id: Uuid,
    pub libelle: String,
    pub cours: Vec<Uuid>,
}

/// STR-58 : un cours d'une barrette.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlignementMembreDto {
    pub alignement_id: Uuid,
    pub alignement: String,
    pub cours_id: Uuid,
    pub cours: String,
    pub cible_code: String,
}

/// STR-111 / 112 : filtre d'une liste d'élèves.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ListeFiltreDto {
    pub annee_id: Uuid,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub cours_id: Option<Uuid>,
    #[serde(default)]
    pub offre_id: Option<Uuid>,
    #[serde(default)]
    pub regime: Option<String>,
    /// Liste d'affichage de rentrée (R-S9) : prénom et initiale seulement.
    #[serde(default)]
    pub affichage: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LigneListeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub regime: Option<String>,
    pub enseignements: Option<String>,
}

/// STR-113 : une ligne de reprise datée. `genre` : `classe`, `groupe` ou `enseignement`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LigneRepriseDto {
    #[serde(default)]
    pub ine: Option<String>,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub prenom: String,
    pub genre: String,
    pub code: String,
    pub debut: chrono::NaiveDate,
    #[serde(default)]
    pub fin: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RejetRepriseDto {
    pub ligne: i64,
    pub motif: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RapportRepriseDto {
    pub apercu: bool,
    pub a_creer: i64,
    pub deja_presentes: i64,
    pub rejets: Vec<RejetRepriseDto>,
}
