//! Discipline (socle 13, lot D10) : vigilance et pilotage. JSON des structures d'`ent-db::discipline_d10` (champs
//! inconnus ignorés, codes en chaînes). Aucune logique métier : les seuils, les raisons d'une alerte, le secret
//! statistique (cases de 1 à 4 masquées), les droits et les clôtures admises sont calculés et décidés par le serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleVigilanceDto {
    pub id: Uuid,
    pub indicateur: String,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub actif: bool,
    #[serde(default)]
    pub sensibilite: Option<String>,
    pub modifie_le: DateTime<Utc>,
    #[serde(default)]
    pub libelle: String,
}

/// `POST /discipline/vigilance/regles`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglerVigilanceBody {
    pub indicateur: String,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub actif: bool,
}

/// `POST /discipline/vigilance/sensibilite`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensibiliteBody {
    pub sensibilite: String,
}

/// `POST /discipline/vigilance/evaluation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationDto {
    pub alertes_creees: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteVigilanceDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub indicateur: String,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub constatee_le: NaiveDate,
    pub valeur: i16,
    pub etat: String,
    #[serde(default)]
    pub pris_en_charge_par: Option<Uuid>,
    #[serde(default)]
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub cloture: Option<String>,
    #[serde(default)]
    pub close_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub regle: String,
    #[serde(default)]
    pub raisons: String,
}

/// Un fait compté par une alerte : sa nature, son identifiant et sa date, jamais son texte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitAlerteDto {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub fait_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteDetailDto {
    pub alerte: AlerteVigilanceDto,
    pub faits: Vec<FaitAlerteDto>,
}

/// `POST /discipline/alertes/{id}/cloture`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClotureBody {
    pub cloture: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveSuiviDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub punitions: i64,
    #[serde(default)]
    pub incidents: i64,
    #[serde(default)]
    pub dernier_fait_le: Option<NaiveDate>,
}

/// `POST /discipline/eleves/{id}/suivre`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuivreBody {
    pub jours: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteDto {
    pub code: String,
    pub libelle: String,
    pub n: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanctionSyntheseDto {
    pub categorie: String,
    pub decision_le: NaiveDate,
    #[serde(default)]
    pub sursis: Option<String>,
    #[serde(default)]
    pub libelle: String,
}

/// Synthèse vie scolaire pour le conseil de classe : comptes et sanctions non effacées, aucun texte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseConseilDto {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub punitions: Vec<CompteDto>,
    pub exclusions_cours: i64,
    pub retenues_faites: i64,
    pub retenues_manquees: i64,
    pub observations_positives: i64,
    pub observations_negatives: i64,
    pub sanctions: Vec<SanctionSyntheseDto>,
    pub mesures_en_cours: i64,
    pub suivi_educatif_en_cours: bool,
}

/// Tableau de bord de la vie scolaire. Les tuiles réservées valent `null` sans le droit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauDeBordDto {
    pub jour: NaiveDate,
    pub incidents_du_jour: i64,
    pub incidents_a_traiter: i64,
    pub incidents_graves_a_traiter: i64,
    pub exclusions_cours_du_jour: i64,
    pub retenues_du_jour: i64,
    pub eleves_en_retenue_du_jour: i64,
    pub procedures_a_echeance: i64,
    pub suivis_a_bilan: i64,
    pub mesures_a_bilan: i64,
    #[serde(default)]
    pub alertes_ouvertes: Option<i64>,
    #[serde(default)]
    pub rappels_faits_etablissement: Option<i64>,
}

/// Une ligne du registre anonymisé des sanctions : ni nom ni numéro.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneRegistreDto {
    pub decision_le: NaiveDate,
    pub categorie: String,
    #[serde(default)]
    pub duree_jours: Option<i16>,
    #[serde(default)]
    pub sursis: Option<String>,
    #[serde(default)]
    pub sursis_jours: Option<i16>,
    #[serde(default)]
    pub instance: Option<String>,
    #[serde(default)]
    pub faits: Option<String>,
    pub recours: bool,
    pub annulee: bool,
    #[serde(default)]
    pub libelle: String,
}

/// Une case d'un tableau sous secret statistique : `n` vaut `null` quand la case est masquée (1 à 4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseDto {
    pub cle: String,
    pub libelle: String,
    #[serde(default)]
    pub n: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanCaDto {
    pub annee: i32,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub sanctions: Option<i64>,
    pub sanctions_par_categorie: Vec<CaseDto>,
    #[serde(default)]
    pub conseils_tenus: Option<i64>,
    #[serde(default)]
    pub demandes_saisine: Option<i64>,
    #[serde(default)]
    pub saisines_accordees: Option<i64>,
    #[serde(default)]
    pub saisines_refusees: Option<i64>,
    #[serde(default)]
    pub saisines_en_attente: Option<i64>,
    #[serde(default)]
    pub punitions: Option<i64>,
    #[serde(default)]
    pub exclusions_cours: Option<i64>,
    #[serde(default)]
    pub mesures_conservatoires: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndicateursDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub incidents_par_mois: Vec<CaseDto>,
    pub incidents_par_lieu: Vec<CaseDto>,
    pub incidents_par_gravite: Vec<CaseDto>,
    pub punitions_par_nature: Vec<CaseDto>,
    pub exclusions_cours_par_mois: Vec<CaseDto>,
    pub sanctions_par_categorie: Vec<CaseDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanHarcelementDto {
    pub annee: i32,
    #[serde(default)]
    pub signalements: Option<i64>,
    #[serde(default)]
    pub signalements_non_fondes: Option<i64>,
    #[serde(default)]
    pub situations: Option<i64>,
    pub situations_par_nature: Vec<CaseDto>,
    pub situations_par_issue: Vec<CaseDto>,
    #[serde(default)]
    pub situations_en_cours: Option<i64>,
    #[serde(default)]
    pub faits_etablis: Option<i64>,
    #[serde(default)]
    pub transmissions: Option<i64>,
}

/// `POST /discipline/signalements-externes` : tracer (ScolIA n'envoie rien).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracerSignalementBody {
    pub destinataire: String,
    pub objet: String,
    pub objet_id: Option<Uuid>,
    pub signale_le: NaiveDate,
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalementExterneDto {
    pub id: Uuid,
    pub destinataire: String,
    pub objet_type: String,
    #[serde(default)]
    pub objet_id: Option<Uuid>,
    pub signale_le: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
    pub par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

/// Rappel « Faits établissement » : un incident grave sans trace de signalement, sans nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RappelFaitsEtablissementDto {
    pub incident_id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    #[serde(default)]
    pub categories: Option<String>,
}

// ── Listes fermées (code, libellé), copiées d'`ent-discipline::vocab` et gardées par un test d'`ent-api` ─────────

pub const INDICATEURS: [(&str, &str); 5] = [
    ("punitions", "Punitions"),
    ("exclusions_cours", "Exclusions de cours"),
    ("observations_negatives", "Observations négatives"),
    ("retenues_manquees", "Retenues manquées"),
    ("incidents", "Incidents (auteur présumé)"),
];

pub const SENSIBILITES: [(&str, &str); 3] = [
    ("basse", "Basse"),
    ("normale", "Normale"),
    ("haute", "Haute"),
];

pub const CLOTURES: [(&str, &str); 6] = [
    ("entretien_eleve", "Entretien avec l'élève"),
    ("contact_famille", "Contact avec la famille"),
    ("suivi_educatif", "Suivi éducatif ouvert ou en cours"),
    ("mesure_educative", "Mesure éducative"),
    ("deja_connu", "Situation déjà connue et suivie"),
    ("sans_suite", "Sans suite"),
];

pub const DESTINATAIRES: [(&str, &str); 6] = [
    (
        "faits_etablissement",
        "Faits établissement (autorité académique)",
    ),
    ("procureur", "Procureur de la République"),
    (
        "information_preoccupante",
        "Information préoccupante (CRIP)",
    ),
    ("police", "Police ou gendarmerie"),
    ("equipe_mobile_securite", "Équipe mobile de sécurité"),
    (
        "retrait_contenu",
        "Demande de retrait d'un contenu en ligne",
    ),
];

pub const OBJETS_SIGNALEMENT: [(&str, &str); 3] = [
    ("incident", "Incident"),
    ("situation", "Situation de harcèlement"),
    ("aucun", "Sans objet dans ScolIA"),
];

/// Bornes du serveur (`ent-discipline::vigilance::bornes`), reprises pour prévenir avant l'envoi.
pub const SEUIL_MIN: i16 = 2;
pub const SEUIL_MAX: i16 = 20;
pub const FENETRE_MIN: i16 = 7;
pub const FENETRE_MAX: i16 = 120;
pub const SUIVI_MAX_JOURS: i64 = 90;
pub const SUIVI_DEFAUT_JOURS: i64 = 30;
pub const REFERENCE_MAX: usize = 80;
pub const SECRET: i64 = 5;
