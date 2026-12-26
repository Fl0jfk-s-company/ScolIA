//! Socle 44, lot RM7 : sécurité des locaux (registre de sécurité d'un ERP, CCH R143-44). Formes des échanges
//! `/materiel/securite/*`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuReglageDto {
    /// Catégorie de l'établissement recevant du public (1 à 5), si connue.
    pub categorie_erp: Option<i16>,
    /// Locaux à sommeil (internat) : change la périodicité des visites de la commission.
    pub hebergement: bool,
    /// Périodicité des visites imposée par la commission (mois) ; absente : tableau de l'article GE 4.
    pub commission_mois: Option<i32>,
    pub exercices_par_an: i32,
    pub rappel_jours: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuControleDto {
    pub id: Uuid,
    pub type_controle: String,
    pub libelle: String,
    pub batiment_id: Option<Uuid>,
    pub batiment_libelle: Option<String>,
    pub periodicite_mois: i32,
    pub organisme_requis: bool,
    /// `etablissement`, `collectivite` ou `organisme_gestion`.
    pub commandee_par: String,
    pub derniere_le: Option<NaiveDate>,
    pub prochaine_le: NaiveDate,
    /// Action en cours (commande passée, relance) quand la vérification est échue ou proche.
    pub suivi: Option<String>,
    pub suivi_le: Option<NaiveDate>,
    pub actif: bool,
    pub version: i32,
    /// `a_jour`, `proche` ou `depasse`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuControleSaisieDto {
    pub type_controle: String,
    pub libelle: String,
    #[serde(default)]
    pub batiment_id: Option<Uuid>,
    #[serde(default)]
    pub periodicite_mois: Option<i32>,
    #[serde(default)]
    pub organisme_requis: Option<bool>,
    pub commandee_par: String,
    #[serde(default)]
    pub derniere_le: Option<NaiveDate>,
    #[serde(default)]
    pub prochaine_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuControleModifDto {
    pub version: i32,
    pub periodicite_mois: i32,
    pub prochaine_le: NaiveDate,
    pub commandee_par: String,
    #[serde(default)]
    pub suivi: Option<String>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuVerificationDto {
    pub id: Uuid,
    pub controle_id: Uuid,
    pub controle_libelle: String,
    pub realisee_le: NaiveDate,
    pub organisme: Option<String>,
    /// `conforme`, `observations` ou `non_conforme`.
    pub resultat: String,
    pub rapport_ref: Option<String>,
    pub prochaine_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuVerificationSaisieDto {
    pub realisee_le: NaiveDate,
    #[serde(default)]
    pub organisme: Option<String>,
    pub resultat: String,
    #[serde(default)]
    pub rapport_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuCommissionDto {
    pub id: Uuid,
    pub passee_le: NaiveDate,
    /// `periodique`, `inopinee` ou `reception`.
    pub type_visite: String,
    /// `favorable` ou `defavorable`.
    pub avis: String,
    pub pv_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuCommissionSaisieDto {
    pub passee_le: NaiveDate,
    pub type_visite: String,
    pub avis: String,
    #[serde(default)]
    pub pv_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuPrescriptionDto {
    pub id: Uuid,
    pub verification_id: Option<Uuid>,
    pub commission_id: Option<Uuid>,
    /// Libellé de la vérification ou de la visite d'origine.
    pub origine: Option<String>,
    pub libelle: String,
    pub responsable_user_id: Uuid,
    pub responsable_nom: String,
    pub echeance: NaiveDate,
    pub levee_le: Option<NaiveDate>,
    pub justificatif: Option<String>,
    pub en_retard: bool,
    pub mienne: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuPrescriptionSaisieDto {
    pub libelle: String,
    pub responsable_user_id: Uuid,
    pub echeance: NaiveDate,
    #[serde(default)]
    pub verification_id: Option<Uuid>,
    #[serde(default)]
    pub commission_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuLeveeDto {
    /// Facture, attestation, photo : référence du justificatif.
    pub justificatif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuEntreeDto {
    pub id: Uuid,
    /// `travaux`, `personnel_securite`, `consignes` ou `exercice`.
    pub rubrique: String,
    pub date: NaiveDate,
    pub libelle: String,
    pub detail: Option<String>,
    pub entreprise: Option<String>,
    pub motif_annulation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuEntreeSaisieDto {
    pub rubrique: String,
    pub date: NaiveDate,
    pub libelle: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub entreprise: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuAnnulationDto {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuExerciceDto {
    pub date: NaiveDate,
    /// `registre`, `alerte` (accueil) ou `internat`.
    pub origine: String,
    pub libelle: String,
    pub de_nuit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuObligationExercicesDto {
    /// `fait`, `a_faire` ou `en_retard` (premier exercice dans le mois qui suit la rentrée).
    pub premier_mois: String,
    pub echeance_premier: NaiveDate,
    pub faits: i32,
    pub attendus: i32,
    pub fin_annee: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuDgiDto {
    pub id: Uuid,
    pub numero: i32,
    pub signale_le: DateTime<Utc>,
    pub lieu: String,
    pub description: String,
    pub signale_par_nom: String,
    pub mesures: Option<String>,
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuDgiSaisieDto {
    pub lieu: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuDgiSuiviDto {
    pub mesures: String,
    pub clore: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuTableauDto {
    pub reglage: SecuReglageDto,
    pub controles_depasses: i64,
    pub controles_proches: i64,
    pub prescriptions_ouvertes: i64,
    pub prescriptions_en_retard: i64,
    pub commission_derniere: Option<NaiveDate>,
    pub commission_avis: Option<String>,
    pub commission_prochaine: Option<NaiveDate>,
    pub exercices: Option<SecuObligationExercicesDto>,
    pub dgi_ouverts: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuRegistreDto {
    pub edite_le: NaiveDate,
    pub tableau: SecuTableauDto,
    /// Travaux, personnel de sécurité, consignes et exercices saisis (annulations visibles).
    pub entrees: Vec<SecuEntreeDto>,
    pub controles: Vec<SecuControleDto>,
    pub verifications: Vec<SecuVerificationDto>,
    pub commissions: Vec<SecuCommissionDto>,
    pub prescriptions: Vec<SecuPrescriptionDto>,
    pub exercices: Vec<SecuExerciceDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecuPersonneDto {
    pub user_id: Uuid,
    pub nom: String,
}
