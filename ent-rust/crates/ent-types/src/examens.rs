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
    (
        "nationale_locale",
        "Examen national, épreuves au collège ou lycée",
    ),
    ("centre_national", "Examen national, centre d'examen"),
    ("certification", "Certification"),
];

/// Règle de prise en compte des notes d'une session.
pub const REGLES_NOTES: [(&str, &str); 3] = [
    (
        "evaluation_commune_comptee",
        "Évaluation commune, comptée dans la moyenne",
    ),
    (
        "evaluation_commune_non_comptee",
        "Évaluation commune, non comptée",
    ),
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

pub const UNITES_MESURE: [(&str, &str); 3] = [
    ("minutes", "Minutes"),
    ("fraction", "Fraction du temps"),
    ("aucun", "Sans paramètre"),
];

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
    #[serde(default)]
    pub calendrier_publie: bool,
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

// ── EX3 : salles, placement, contrôle ──────────────────────────────────────────────────────────

/// Problèmes du contrôle du plan (liste fermée du serveur, `Probleme.code`).
pub const PROBLEMES_CONTROLE: [(&str, &str); 6] = [
    ("candidat_sans_place", "Un candidat n'a pas de place"),
    ("salle_sans_responsable", "Une salle n'a pas de responsable"),
    (
        "capacite_depassee",
        "Une salle dépasse sa capacité d'examen",
    ),
    (
        "voisins_adjacents",
        "Deux élèves à séparer sont côte à côte",
    ),
    ("aucune_salle", "Aucune salle n'est prévue pour l'épreuve"),
    ("salle_sans_surveillant", "Une salle n'a pas de surveillant"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleSalleDto {
    pub salle_id: Uuid,
    /// Absente : la moitié de la capacité ordinaire de la salle.
    #[serde(default)]
    pub capacite_utile: Option<i16>,
    #[serde(default)]
    pub a_part: bool,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifSalleDto {
    pub capacite_utile: i16,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    /// Absente : fin de l'épreuve (durée de base).
    #[serde(default)]
    pub fin_prevue: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalleEpreuveDto {
    pub id: Uuid,
    pub salle_id: Uuid,
    pub libelle: String,
    pub capacite_utile: i16,
    pub a_part: bool,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    pub fin_prevue: DateTime<Utc>,
    pub places: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceExamenDto {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub salle_epreuve_id: Uuid,
    pub salle: String,
    pub numero_table: i16,
    pub verrouillee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceProposeeDto {
    pub candidat_id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub numero_table: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDto {
    pub places: Vec<PlaceProposeeDto>,
    pub sans_place: Vec<Uuid>,
    pub voisins_restants: Vec<(Uuid, Uuid)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeplacerPlaceDto {
    pub salle_epreuve_id: Uuid,
    pub numero_table: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemeDto {
    pub code: String,
    #[serde(default)]
    pub candidat_id: Option<Uuid>,
    #[serde(default)]
    pub salle_epreuve_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDto {
    pub pret: bool,
    pub problemes: Vec<ProblemeDto>,
}

// ── EX4 : surveillances ────────────────────────────────────────────────────────────────────────

pub const ROLES_SURVEILLANCE: [(&str, &str); 4] = [
    ("surveillant", "Surveillant"),
    ("secretaire", "Secrétaire d'examen"),
    ("lecteur", "Lecteur"),
    ("appariteur", "Appariteur"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleSurveillanceDto {
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelleIndisponibiliteDto {
    /// Absent : la personne qui déclare.
    #[serde(default)]
    pub user_id: Option<Uuid>,
    pub du: DateTime<Utc>,
    pub au: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandePropositionDto {
    /// Personnes parmi lesquelles choisir (au plus 200).
    pub pool: Vec<Uuid>,
    /// Surveillants voulus par salle (1 à 10).
    pub par_salle: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurveillanceDto {
    pub id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}

/// Un erratum (correction du sujet communiquée en cours d'épreuve, EXA-422). `nb_lus` et `nb_attendus` : suivi de la gestion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErratumExamenDto {
    pub id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle_epreuve: String,
    pub numero: i16,
    pub texte: String,
    pub publie_le: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub lu: bool,
    #[serde(default)]
    pub nb_lus: Option<i64>,
    #[serde(default)]
    pub nb_attendus: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouvelErratumDto {
    pub texte: String,
}

/// Longueur maximale d'un erratum (comme le serveur).
pub const ERRATUM_TEXTE_MAX: usize = 600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaSurveillanceDto {
    pub id: Uuid,
    /// La salle de l'épreuve (appel, émargement et incidents depuis le mobile).
    #[serde(default)]
    pub salle_epreuve_id: Option<Uuid>,
    pub epreuve_id: Uuid,
    pub libelle_epreuve: String,
    pub salle: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// Proposée à la reprise par un collègue.
    #[serde(default)]
    pub echange_demande: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchangeOuvertDto {
    pub surveillance_id: Uuid,
    pub demandeur: String,
    pub libelle_epreuve: String,
    pub salle: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeuresSurveillantDto {
    pub user_id: Uuid,
    pub surveillances: i64,
    pub minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectationDto {
    pub salle_epreuve_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionDto {
    pub affectations: Vec<AffectationDto>,
    /// Salles pour lesquelles le pool ne suffit pas.
    pub manques: Vec<Uuid>,
    /// Personnes écartées (absentes ou en cours).
    #[serde(default)]
    pub ecartes: Vec<EcarteDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcarteDto {
    pub user_id: Uuid,
    /// `absent` ou `en_cours`.
    pub motif: String,
}

// ── EX6 (lecture) : mes convocations ───────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvocationDto {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub salle: String,
    pub numero_table: i16,
    #[serde(default)]
    pub materiel: Option<String>,
    /// L'épreuve a été modifiée depuis sa première publication.
    pub modifiee: bool,
    pub mesures: Vec<String>,
}
