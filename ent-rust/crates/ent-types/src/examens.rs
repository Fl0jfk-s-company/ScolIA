//! Examens (socle 38) : types partagés avec le web pour les lots EX1 (référentiels, calendrier, règles) et EX2
//! (sessions, épreuves, publics, candidats). Routes `ent-api/src/examens_ex1.rs` et `examens_ex2.rs`. Aucune logique
//! métier : le serveur décide de tout. Les listes fermées ci-dessous sont les mêmes que celles d'`ent-db`
//! (`examens_ex1.rs`, `examens_ex2.rs`) ; un test de parité (`ent-db/src/tests_examens_web_parite.rs`) les compare.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Natures de date du calendrier national (liste fermée du serveur).
pub const NATURES_DATE: [(&str, &str); 9] = [
    ("inscription_limite", "Fin des inscriptions"),
    ("confirmation_limite", "Fin des confirmations d'inscription"),
    ("amenagement_limite", "Fin des demandes d'aménagement"),
    ("convocations_dispo", "Convocations disponibles"),
    ("resultats_dnb", "Résultats du brevet"),
    ("resultats_bac", "Résultats du baccalauréat"),
    ("lsl_limite", "Fin de saisie du livret scolaire"),
    ("eam", "Épreuves anticipées et aménagées"),
    ("autre", "Autre date"),
];

/// Natures de session.
pub const NATURES_SESSION: [(&str, &str); 4] = [
    ("interne", "Examen interne"),
    ("nationale_locale", "Examen national, épreuves au collège ou lycée"),
    ("centre_national", "Examen national, centre d'examen"),
    ("certification", "Certification"),
];

/// Règle de prise en compte des notes d'une session.
pub const REGLES_NOTES: [(&str, &str); 3] = [
    ("evaluation_commune_comptee", "Évaluation commune, comptée dans la moyenne"),
    ("evaluation_commune_non_comptee", "Évaluation commune, non comptée"),
    ("hors_carnet", "Hors carnet de notes"),
];

/// Natures d'épreuve.
pub const NATURES_EPREUVE: [(&str, &str); 5] = [
    ("ecrit", "Écrit"),
    ("oral", "Oral"),
    ("pratique", "Pratique"),
    ("qcm", "QCM"),
    ("numerique", "Sur ordinateur"),
];

pub const FAMILLES_MESURE: [(&str, &str); 6] = [
    ("temps", "Temps"),
    ("salle", "Salle"),
    ("personne", "Aide humaine"),
    ("materiel", "Matériel"),
    ("sujet", "Sujet"),
    ("autre", "Autre"),
];

pub const UNITES_MESURE: [(&str, &str); 3] = [("minutes", "Minutes"), ("fraction", "Fraction du temps"), ("aucun", "Sans paramètre")];

pub const NATURES_CERTIFICATION: [(&str, &str); 6] = [
    ("pix", "Pix"),
    ("assr1", "ASSR, premier niveau"),
    ("assr2", "ASSR, second niveau"),
    ("asns", "Savoir nager"),
    ("psc1", "PSC1"),
    ("libre", "Libre"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureRefDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub famille: String,
    pub parametre_unite: String,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleMesureRefDto {
    pub code: String,
    pub libelle: String,
    pub famille: String,
    pub parametre_unite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificationDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleCertificationDto {
    pub code: String,
    pub libelle: String,
    pub nature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateExamenDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    #[serde(default)]
    pub heure: Option<NaiveTime>,
    pub libelle: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleDateDto {
    /// Absente : l'année courante.
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    pub nature: String,
    pub le: NaiveDate,
    #[serde(default)]
    pub heure: Option<NaiveTime>,
    pub libelle: String,
    pub source: String,
    /// Date remplacée (corrigée) : retirée dans la même transaction.
    #[serde(default)]
    pub remplace: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglesDto {
    pub retard_admission_minutes: i16,
    pub correction_propres_eleves: bool,
    pub anonymat_defaut: bool,
    pub gel_sujet_jours: i16,
    pub simulation_dnb_familles: bool,
    pub copie_convocation_majeur: bool,
    pub rappel_signature_j1: i16,
    pub rappel_signature_j2: i16,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MajReglesDto {
    /// Version lue : refus si une autre modification est passée entre-temps.
    pub version: i32,
    pub retard_admission_minutes: i16,
    pub correction_propres_eleves: bool,
    pub anonymat_defaut: bool,
    pub gel_sujet_jours: i16,
    pub simulation_dnb_familles: bool,
    pub copie_convocation_majeur: bool,
    pub rappel_signature_j1: i16,
    pub rappel_signature_j2: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleSessionDto {
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    pub nature: String,
    #[serde(default)]
    pub gabarit_code: Option<String>,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    #[serde(default)]
    pub regle_notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionExamenDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub gabarit_code: Option<String>,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    pub regle_notes: String,
    pub etat: String,
    pub version: i32,
    pub epreuves: i64,
    pub candidats: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleEpreuveDto {
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    #[serde(default)]
    pub materiel: Option<String>,
    /// Absent : la règle de l'établissement.
    #[serde(default)]
    pub anonymat: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifEpreuveDto {
    pub version: i32,
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    #[serde(default)]
    pub materiel: Option<String>,
    pub anonymat: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpreuveExamenDto {
    pub id: Uuid,
    pub session_id: Uuid,
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    pub libelle: String,
    pub nature: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    #[serde(default)]
    pub materiel: Option<String>,
    pub anonymat: bool,
    pub etat: String,
    pub version: i32,
    pub candidats: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDetailDto {
    pub session: SessionExamenDto,
    pub epreuves: Vec<EpreuveExamenDto>,
}

/// Une cible de public : exactement l'un des quatre champs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiblePublicDto {
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicExamenDto {
    pub id: Uuid,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatExamenDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub statut: String,
    #[serde(default)]
    pub motif_exemption: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicationSessionDto {
    pub titre: String,
    /// Absent : 364 jours.
    #[serde(default)]
    pub decalage_jours: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifDto {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDto {
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreeDto {
    pub id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjoutesDto {
    pub ajoutes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NombreCandidatsDto {
    pub candidats: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecalculDto {
    pub ajoutes: i64,
    pub retires: i64,
}
