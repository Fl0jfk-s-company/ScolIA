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
