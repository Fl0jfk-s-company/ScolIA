//! Socle 28, lots MS2, MS3 et MS6 : portes de la mise en service, prérequis, étapes de paramétrage, modules et régimes, suivi des
//! comptes. Le catalogue est ici, en clair ; la base ne garde que ce qu'une personne a décidé.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── Portes et prérequis (MS2) ─────────────────────────────────────────────────────────────────────────────────────────

pub const DONNEES_REELLES: &str = "donnees_reelles";
pub const OUVERT_PERSONNELS: &str = "ouvert_personnels";
pub const OUVERT_FAMILLES: &str = "ouvert_familles";

/// `(code, titre, ce que la porte fermée empêche)`, dans l'ordre d'ouverture.
pub const PORTES: [(&str, &str, &str); 3] = [
    (
        DONNEES_REELLES,
        "Données réelles",
        "Fermée : aucun import d'élèves, de familles ou de personnels.",
    ),
    (
        OUVERT_PERSONNELS,
        "Ouverture aux personnels",
        "Fermée : seuls la direction, le secrétariat et l'administrateur entrent dans l'ENT.",
    ),
    (
        OUVERT_FAMILLES,
        "Ouverture aux familles et aux élèves",
        "Fermée : les familles et les élèves voient une page d'information à la connexion.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModePrerequis {
    /// Calculé par le système à chaque lecture.
    Verifie,
    /// Calculé par le système, ou à défaut attesté avec la référence de la preuve.
    VerifieOuAtteste,
    /// Attesté par une personne, avec la référence de la preuve.
    Atteste,
    /// Attesté par l'opérateur de la plateforme (hébergement).
    Operateur,
}

pub struct Prerequis {
    pub code: &'static str,
    pub porte: &'static str,
    pub libelle: &'static str,
    pub aide: &'static str,
    pub mode: ModePrerequis,
    /// Obligation légale : aucune dérogation possible (R-MSE2).
    pub legal: bool,
    /// Écran où régler ce qui manque.
    pub lien: Option<&'static str>,
}

const fn p(
    code: &'static str,
    porte: &'static str,
    libelle: &'static str,
    aide: &'static str,
    mode: ModePrerequis,
    legal: bool,
    lien: Option<&'static str>,
) -> Prerequis {
    Prerequis {
        code,
        porte,
        libelle,
        aide,
        mode,
        legal,
        lien,
    }
}

use ModePrerequis::{Atteste, Operateur, Verifie, VerifieOuAtteste};

pub const PREREQUIS: &[Prerequis] = &[
    p(
        "accord_ecrit",
        DONNEES_REELLES,
        "Accord écrit de l'établissement",
        "Courrier ou contrat signé par le chef d'établissement.",
        Atteste,
        true,
        None,
    ),
    p(
        "dpo_designe",
        DONNEES_REELLES,
        "Délégué à la protection des données désigné",
        "Nom et contact saisis dans le registre.",
        VerifieOuAtteste,
        true,
        None,
    ),
    p(
        "aipd_validee",
        DONNEES_REELLES,
        "Analyse d'impact validée",
        "Ou décision motivée du délégué à la protection des données.",
        VerifieOuAtteste,
        true,
        None,
    ),
    p(
        "durees_validees",
        DONNEES_REELLES,
        "Durées de conservation validées",
        "Au moins une durée validée, et aucune proposition en attente.",
        VerifieOuAtteste,
        true,
        None,
    ),
    p(
        "procedures_rgpd",
        DONNEES_REELLES,
        "Procédures des demandes et des violations connues",
        "La direction sait qui répond à une demande et qui déclare une fuite.",
        Atteste,
        true,
        None,
    ),
    p(
        "sous_traitance",
        DONNEES_REELLES,
        "Contrat de sous-traitance signé",
        "Suivi par la plateforme, visible dans « Mon contrat ».",
        VerifieOuAtteste,
        true,
        Some("/web/direction/contrat"),
    ),
    p(
        "hebergement",
        DONNEES_REELLES,
        "Hébergement sécurisé",
        "Base fermée au réseau public, chiffrement, secrets protégés : attesté par la plateforme.",
        Operateur,
        true,
        None,
    ),
    p(
        "restauration",
        DONNEES_REELLES,
        "Restauration des sauvegardes testée",
        "Un exercice réussi depuis moins de douze mois, attesté par la plateforme.",
        Operateur,
        true,
        None,
    ),
    p(
        "annee_prete",
        OUVERT_PERSONNELS,
        "Année scolaire et classes prêtes",
        "Une année en cours et au moins une classe.",
        Verifie,
        false,
        Some("/web/parametres/etablissement"),
    ),
    p(
        "personnels_actives",
        OUVERT_PERSONNELS,
        "Comptes des personnels activés",
        "La part exigée se règle ci-dessous (80 % au départ).",
        Verifie,
        false,
        Some("/web/direction/activation"),
    ),
    p(
        "roles_revus",
        OUVERT_PERSONNELS,
        "Rôles et droits relus",
        "La direction a parcouru « Rôles et droits ».",
        Atteste,
        false,
        Some("/web/direction/roles"),
    ),
    p(
        "avis_absence_teste",
        OUVERT_PERSONNELS,
        "Avis d'absence testé de bout en bout",
        "Un avis d'essai envoyé et reçu depuis moins de 90 jours.",
        Verifie,
        false,
        None,
    ),
    p(
        "mentions_publiees",
        OUVERT_FAMILLES,
        "Mentions d'information publiées",
        "Celles des familles, dans la protection des données.",
        VerifieOuAtteste,
        true,
        None,
    ),
    p(
        "personnels_ouverts",
        OUVERT_FAMILLES,
        "ENT déjà ouvert aux personnels",
        "Les familles écriront à quelqu'un qui lit.",
        Verifie,
        false,
        None,
    ),
    p(
        "message_familles",
        OUVERT_FAMILLES,
        "Message d'activation relu par la direction",
        "Celui que recevront les familles.",
        Atteste,
        false,
        Some("/web/direction/activation"),
    ),
    p(
        "referent_support",
        OUVERT_FAMILLES,
        "Référent des familles désigné",
        "La personne qui répond aux difficultés de connexion.",
        Verifie,
        false,
        None,
    ),
];

pub fn prerequis(code: &str) -> Option<&'static Prerequis> {
    PREREQUIS.iter().find(|x| x.code == code)
}

pub fn titre_porte(code: &str) -> &'static str {
    PORTES
        .iter()
        .find(|(c, _, _)| *c == code)
        .map_or("Porte", |(_, t, _)| t)
}

/// Étapes du paramétrage : `(code, titre, description, écran, vérifiée par le système)`.
pub const ETAPES: &[(&str, &str, &str, &str, bool)] = &[
    (
        "identite",
        "Identité et sites",
        "Nom, adresse, numéro de l'établissement.",
        "/web/parametres/etablissement",
        true,
    ),
    (
        "annee",
        "Année scolaire et calendrier",
        "Dates, vacances, périodes de notes.",
        "/web/parametres/etablissement",
        true,
    ),
    (
        "classes",
        "Classes",
        "Classes de l'année, une fois l'année ouverte.",
        "/web/classes",
        true,
    ),
    (
        "personnels",
        "Personnels",
        "Fiches des professeurs et des services.",
        "/web/personnels/annuaire",
        true,
    ),
    (
        "roles",
        "Rôles et droits",
        "Qui voit et fait quoi. Les réglages de départ conviennent souvent.",
        "/web/direction/roles",
        false,
    ),
    (
        "eleves",
        "Élèves et familles",
        "Import SIECLE ou saisie.",
        "/web/imports/siecle",
        true,
    ),
    (
        "emploi_du_temps",
        "Emploi du temps",
        "Import ou saisie des cours.",
        "/web/emploi-du-temps",
        true,
    ),
    (
        "absences",
        "Appel et avis d'absence",
        "Seuils et textes des avis, puis avis d'essai.",
        "/web/assiduite",
        false,
    ),
    (
        "documents",
        "Documents",
        "Logo, signature et modèles de courriers.",
        "/web/documents/identite",
        false,
    ),
    (
        "conformite",
        "Protection des données",
        "Délégué, durées, mentions, analyse d'impact.",
        "/web/rgpd/demandes",
        true,
    ),
    (
        "modules",
        "Modules",
        "Fermer ce que l'établissement n'utilise pas.",
        "/web/direction/modules",
        false,
    ),
    (
        "comptes",
        "Comptes",
        "Inviter les personnels, puis les familles.",
        "/web/direction/activation",
        false,
    ),
];

pub fn etape_connue(code: &str) -> bool {
    ETAPES.iter().any(|e| e.0 == code)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrerequisVue {
    pub code: String,
    pub libelle: String,
    pub aide: String,
    /// `verifie`, `atteste`, `deroge` ou `manquant`.
    pub etat: String,
    /// `verifie`, `verifie_ou_atteste`, `atteste` ou `operateur` : comment il se remplit.
    pub mode: String,
    pub legal: bool,
    pub lien: Option<String>,
    /// Ce que le système a constaté (« 64 % des comptes activés »), ou la preuve citée.
    pub detail: Option<String>,
    pub par: Option<String>,
    pub le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PorteVue {
    pub code: String,
    pub titre: String,
    pub effet: String,
    pub ouverte: bool,
    /// Tous les prérequis sont remplis : la porte peut s'ouvrir.
    pub prete: bool,
    pub prevue_le: Option<NaiveDate>,
    pub motif: Option<String>,
    pub change_le: Option<DateTime<Utc>>,
    pub change_par: Option<String>,
    pub prerequis: Vec<PrerequisVue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EtapeVue {
    pub code: String,
    pub titre: String,
    pub description: String,
    pub lien: String,
    pub faite: bool,
    /// Constatée par le système : rien à cocher.
    pub automatique: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestAvis {
    pub id: Uuid,
    pub resultat: String,
    pub envoye_le: DateTime<Utc>,
    pub par: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReglageMiseEnService {
    pub referent_numerique: Option<Uuid>,
    pub referent_support: Option<Uuid>,
    pub seuil_personnels: i16,
    pub relances_auto: bool,
    /// Une invitation sans suite se ferme après ce nombre de jours (S-569) ; 0 : jamais.
    #[serde(default = "invitations_jours_defaut")]
    pub invitations_jours: i16,
    /// Jours après l'invitation avant la première, puis la seconde relance.
    #[serde(default = "relance_premiere_defaut")]
    pub relance_premiere_jours: i16,
    #[serde(default = "relance_seconde_defaut")]
    pub relance_seconde_jours: i16,
}

const fn relance_premiere_defaut() -> i16 {
    3
}

const fn relance_seconde_defaut() -> i16 {
    10
}

const fn invitations_jours_defaut() -> i16 {
    60
}

/// Choix proposés pour fermer les invitations sans suite.
pub const INVITATIONS_JOURS: [(i16, &str); 4] = [
    (30, "Après 30 jours"),
    (60, "Après 60 jours"),
    (90, "Après 90 jours"),
    (0, "Jamais"),
];

impl Default for ReglageMiseEnService {
    fn default() -> Self {
        Self {
            referent_numerique: None,
            referent_support: None,
            seuil_personnels: 80,
            relances_auto: true,
            invitations_jours: invitations_jours_defaut(),
            relance_premiere_jours: relance_premiere_defaut(),
            relance_seconde_jours: relance_seconde_defaut(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonneChoix {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MiseEnServiceVue {
    pub portes: Vec<PorteVue>,
    pub etapes: Vec<EtapeVue>,
    pub reglage: ReglageMiseEnService,
    pub dernier_test: Option<TestAvis>,
    /// Personnels proposés comme référents (direction, secrétariat, vie scolaire).
    pub referents_possibles: Vec<PersonneChoix>,
    pub peut_gerer: bool,
    pub peut_ouvrir: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChangerPorte {
    pub ouvrir: bool,
    /// Obligatoire pour fermer.
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanifierPorte {
    pub prevue_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AttesterPrerequis {
    /// `false` : retire l'attestation ou la dérogation.
    pub rempli: bool,
    /// Vrai : la preuve manque mais la direction décide de passer outre (prérequis non légaux seulement).
    #[serde(default)]
    pub deroger: bool,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CocherEtape {
    pub faite: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LigneJournalMes {
    pub le: DateTime<Utc>,
    pub par: String,
    pub resume: String,
}

// ── Modules et régimes (MS3) ──────────────────────────────────────────────────────────────────────────────────────────

pub struct ModuleConnu {
    pub code: &'static str,
    pub titre: &'static str,
    pub description: &'static str,
    /// Faux : le module fait partie du cœur, seul son régime se règle.
    pub fermable: bool,
    /// Premiers segments des adresses du serveur.
    pub api: &'static [&'static str],
    /// Débuts des adresses d'écran.
    pub web: &'static [&'static str],
}

macro_rules! m {
    ($c:literal, $t:literal, $d:literal, $f:literal, $a:expr, $w:expr) => {
        ModuleConnu {
            code: $c,
            titre: $t,
            description: $d,
            fermable: $f,
            api: &$a,
            web: &$w,
        }
    };
}

/// Modules qu'un établissement peut fermer ou mettre en doublon. Le cœur (élèves, structure, messagerie, droits) n'y est pas ; la santé
/// garde son propre circuit (avis du délégué, hébergement certifié).
pub const MODULES: &[ModuleConnu] = &[
    m!(
        "assiduite",
        "Appel et absences",
        "Appel, justificatifs, avis aux familles.",
        false,
        ["appels", "assiduite", "absences"],
        ["/web/appel", "/web/assiduite", "/web/absences"]
    ),
    m!(
        "evaluations",
        "Notes et bulletins",
        "Notes, moyennes, bulletins.",
        false,
        ["eva", "evaluations", "devoirs", "note-periodes"],
        ["/web/evaluations", "/web/parametres/notes"]
    ),
    m!(
        "discipline",
        "Discipline",
        "Punitions, retenues, sanctions.",
        true,
        ["discipline"],
        ["/web/discipline"]
    ),
    m!(
        "cahier",
        "Cahier de textes",
        "Travail à faire et contenu des séances.",
        true,
        ["cahier"],
        ["/web/cahier", "/web/cahier-journal"]
    ),
    m!(
        "conseils",
        "Conseils de classe",
        "Préparation, séance, comptes rendus.",
        true,
        ["conseils", "conseils-classe"],
        ["/web/conseils-classe"]
    ),
    m!(
        "orientation",
        "Orientation",
        "Vœux, fiches de dialogue, parcours.",
        true,
        ["orientation", "parcours"],
        [
            "/web/orientation",
            "/web/mon-orientation",
            "/web/fiches-dialogue"
        ]
    ),
    m!(
        "examens",
        "Examens",
        "Sessions, convocations, surveillances.",
        true,
        ["examens"],
        ["/web/examens"]
    ),
    m!(
        "stages",
        "Stages",
        "Conventions, suivi, évaluations.",
        true,
        ["stages", "conventions-stage", "signature-stage"],
        ["/web/stages"]
    ),
    m!(
        "apprentissage",
        "Apprentissage",
        "Contrats, financeurs, suivi.",
        true,
        ["apprentissage"],
        ["/web/apprentissage"]
    ),
    m!(
        "postbac",
        "Post-bac",
        "Colles, BTS, étudiants.",
        true,
        ["postbac"],
        ["/web/postbac"]
    ),
    m!(
        "internat",
        "Internat",
        "Chambres, appels du soir, sorties.",
        true,
        ["internat"],
        ["/web/internat", "/web/famille/internat"]
    ),
    m!(
        "restauration",
        "Restauration",
        "Menus, passages, régimes.",
        true,
        ["repas"],
        ["/web/restauration", "/web/repas", "/web/menus-cantine"]
    ),
    m!(
        "transports",
        "Transports",
        "Circuits et arrêts.",
        true,
        ["transports"],
        ["/web/transports"]
    ),
    m!(
        "periscolaire",
        "Périscolaire",
        "Garderie, étude, activités.",
        true,
        ["periscolaire"],
        ["/web/periscolaire", "/web/activites-enfant"]
    ),
    m!(
        "voyages",
        "Sorties et voyages",
        "Projets, autorisations, budget.",
        true,
        [
            "voyages",
            "voyages-familles",
            "voyages-programmation",
            "voyages-messages",
            "voyages-engagements"
        ],
        ["/web/voyages"]
    ),
    m!(
        "cdi",
        "CDI",
        "Catalogue, prêts, réservations.",
        true,
        ["cdi"],
        ["/web/cdi", "/web/famille/cdi"]
    ),
    m!(
        "materiel",
        "Matériel",
        "Inventaire, prêts, maintenance.",
        true,
        ["materiel"],
        ["/web/materiel"]
    ),
    m!(
        "salles",
        "Réservation de salles",
        "Demandes et planning des salles.",
        true,
        ["espaces"],
        ["/web/salles"]
    ),
    m!(
        "rencontres",
        "Rencontres avec les parents",
        "Créneaux et rendez-vous.",
        true,
        ["rencontres"],
        ["/web/rencontres"]
    ),
    m!(
        "partenariats",
        "Partenaires",
        "Offres et partenariats.",
        true,
        ["partenariats", "offres-partenaires"],
        ["/web/partenariats", "/web/mes-partenariats"]
    ),
    m!(
        "instances",
        "Instances et élections",
        "Conseils, scrutins, comptes rendus.",
        true,
        ["instances", "scrutins"],
        ["/web/instances", "/web/elections"]
    ),
    m!(
        "bourses",
        "Bourses et aides",
        "Dossiers et fonds.",
        true,
        ["bourses"],
        ["/web/bourses", "/web/mes-bourses", "/web/ma-commission"]
    ),
    m!(
        "facturation",
        "Facturation des familles",
        "Factures, paiements, prélèvements, relances.",
        true,
        [
            "facturation",
            "finances",
            "paiements",
            "mandats",
            "repartitions"
        ],
        [
            "/web/mes-factures",
            "/web/mandats",
            "/web/prelevements",
            "/web/reglements",
            "/web/recouvrement",
            "/web/payeurs",
            "/web/plans-apurement",
            "/web/mes-mandats",
            "/web/mes-ibans",
            "/web/mes-prelevements",
            "/web/mes-recus",
            "/web/comptes-debiteurs",
            "/web/porte-monnaie",
            "/web/mon-porte-monnaie",
            "/web/rapprochement",
            "/web/pilotage-paiements",
            "/web/incidents-prelevement",
            "/web/lots-remboursement",
            "/web/surendettement",
            "/web/journal-financier",
            "/web/repartition-payeurs",
            "/web/guichet"
        ]
    ),
    m!(
        "comptabilite",
        "Comptabilité",
        "Écritures, achats, trésorerie.",
        true,
        ["comptabilite"],
        ["/web/comptabilite"]
    ),
    m!(
        "paie",
        "Paie",
        "Bulletins, déclarations sociales.",
        true,
        ["paie"],
        ["/web/paie"]
    ),
    m!(
        "assistant",
        "Assistant",
        "Questions, résumés, aides à la rédaction.",
        true,
        ["ia"],
        ["/web/assistant"]
    ),
];

pub fn module(code: &str) -> Option<&'static ModuleConnu> {
    MODULES.iter().find(|m| m.code == code)
}

/// Module d'une route du serveur (`/cdi/prets` → CDI).
pub fn module_de_route(chemin: &str) -> Option<&'static ModuleConnu> {
    let premier = chemin.trim_start_matches('/').split('/').next()?;
    MODULES.iter().find(|m| m.api.contains(&premier))
}

/// Module d'un écran (`/web/cdi/mes-prets` → CDI).
pub fn module_d_ecran(chemin: &str) -> Option<&'static ModuleConnu> {
    let sous = |d: &str| chemin == d || chemin.strip_prefix(d).is_some_and(|r| r.starts_with('/'));
    MODULES.iter().find(|m| m.web.iter().any(|d| sous(d)))
}

/// Bandeau affiché sur chaque écran d'un module qui n'est pas en usage réel (R-MSE8).
pub fn bandeau_regime(regime: &str) -> Option<&'static str> {
    match regime {
        "doublon" => {
            Some("Doublon : l'outil officiel fait foi. Ce qui est saisi ici sert à comparer.")
        }
        "suivi" => Some("Suivi : ScolIA calcule pour information, sans effet officiel."),
        _ => None,
    }
}

/// Seul module dont ScolIA prévient les familles d'elle-même (avis d'absence et de retard).
pub const MODULE_QUI_AVISE: &str = "assiduite";

pub const REGIMES: [(&str, &str); 3] = [
    ("officiel", "Usage réel"),
    ("doublon", "Doublon (l'outil officiel fait foi)"),
    ("suivi", "Suivi (calculs pour information)"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleVue {
    pub code: String,
    pub titre: String,
    pub description: String,
    pub fermable: bool,
    pub actif: bool,
    pub regime: String,
    pub essai: bool,
    /// En doublon ou en suivi : ScolIA prévient les familles à la place de l'outil officiel (R-MSE9). Vide : le module n'avise personne.
    #[serde(default)]
    pub avise_familles: Option<bool>,
    pub modifie_le: Option<DateTime<Utc>>,
    pub modifie_par: Option<String>,
    /// Titres des étapes du paramétrage que ce module attend encore (MSE-146).
    #[serde(default)]
    pub a_preparer: Vec<String>,
}

/// Étapes du paramétrage sans lesquelles un module ne sert à rien, parmi celles que le système vérifie seul.
pub fn etapes_du_module(code: &str) -> &'static [&'static str] {
    match code {
        "assiduite" | "cahier" => &["annee", "eleves", "emploi_du_temps"],
        "evaluations" | "conseils" | "orientation" | "examens" => &["annee", "classes", "eleves"],
        "discipline" | "stages" | "apprentissage" | "postbac" | "internat" | "restauration"
        | "transports" | "periscolaire" | "voyages" | "cdi" | "rencontres" | "bourses"
        | "facturation" => &["eleves"],
        "instances" => &["personnels", "eleves"],
        "materiel" | "salles" | "paie" => &["personnels"],
        _ => &[],
    }
}

/// Date conseillée pour une porte, d'après la prochaine rentrée : données dès juin, personnels le 25 août, familles une semaine après
/// la rentrée, quand les classes sont stables (MSE-134). `None` une fois la date passée.
pub fn date_conseillee(porte: &str, aujourdhui: NaiveDate) -> Option<NaiveDate> {
    let (mois, jour) = match porte {
        DONNEES_REELLES => (6, 1),
        OUVERT_PERSONNELS => (8, 25),
        OUVERT_FAMILLES => (9, 8),
        _ => return None,
    };
    let annee = if aujourdhui.month() > 9 {
        aujourdhui.year() + 1
    } else {
        aujourdhui.year()
    };
    NaiveDate::from_ymd_opt(annee, mois, jour).filter(|d| *d >= aujourdhui)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReglerModule {
    pub actif: bool,
    pub regime: String,
    #[serde(default)]
    pub essai: bool,
    #[serde(default)]
    pub avise_familles: bool,
}

/// Ce que l'interface doit savoir à l'ouverture : modules fermés, régimes à afficher.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatModules {
    pub fermes: Vec<String>,
    /// Modules en doublon ou en suivi : `(code, régime)`.
    pub regimes: Vec<RegimeModule>,
    /// Vrai : contrat suspendu, tout est en lecture seule.
    #[serde(default)]
    pub lecture_seule: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegimeModule {
    pub code: String,
    pub regime: String,
}

// ── Activation des comptes (MS6) ──────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LigneActivation {
    /// « Professeurs », « Familles », ou une classe.
    pub libelle: String,
    pub comptes: i64,
    /// Lien d'activation envoyé, pas encore ouvert.
    pub invites: i64,
    pub actives: i64,
    pub avec_passkey: i64,
    /// Relance impossible : adresse à corriger.
    pub en_erreur: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SuiviActivation {
    pub populations: Vec<LigneActivation>,
    /// Élèves et familles, classe par classe.
    pub classes: Vec<LigneActivation>,
    pub relances_auto: bool,
    pub adresses_en_erreur: Vec<AdresseEnErreur>,
    /// Invitations fermées faute de suite ; une nouvelle invitation les rouvre.
    #[serde(default)]
    pub fermes: i64,
    /// Nombre de jours avant fermeture ; 0 : jamais.
    #[serde(default)]
    pub invitations_jours: i16,
    #[serde(default = "relance_premiere_defaut")]
    pub relance_premiere_jours: i16,
    #[serde(default = "relance_seconde_defaut")]
    pub relance_seconde_jours: i16,
}

/// Message envoyé aux familles, et rappel : ce que la direction relit avant d'ouvrir (MSE-221). Le lien suit le dernier mot.
pub const MESSAGE_FAMILLES: &str = "Un compte vient de vous être ouvert sur l'ENT de l'établissement de votre enfant. Ce message ne demande jamais votre mot de passe ni un code.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)";
pub const MESSAGE_RELANCE: &str = "Votre compte sur l'ENT de l'établissement n'est pas encore activé. Ce message ne demande jamais votre mot de passe ni un code.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdresseEnErreur {
    pub compte_id: Uuid,
    pub nom: String,
    pub courriel: String,
    pub le: DateTime<Utc>,
}

pub const PIECES_GUICHET: [(&str, &str); 6] = [
    ("carte_identite", "Carte d'identité"),
    ("passeport", "Passeport"),
    ("titre_sejour", "Titre de séjour"),
    ("permis", "Permis de conduire"),
    ("carnet_scolaire", "Carnet ou carte scolaire (élève)"),
    ("connu", "Personne connue de l'agent"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompteGuichet {
    pub id: Uuid,
    pub nom: String,
    pub courriel: String,
    pub profil: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiverGuichet {
    pub piece: String,
}

/// Lien à ouvrir sur le téléphone de la personne, devant l'agent. Montré une fois, valable 15 minutes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LienGuichet {
    pub lien: String,
    /// Le même lien en code à photographier : un carré par ligne de `0` et de `1`.
    pub code: Vec<String>,
    pub expire_le: DateTime<Utc>,
}

// ── Contrat et abonnement (MS12, MS13) ────────────────────────────────────────────────────────────────────────────────

pub const ETATS_CONTRAT: [(&str, &str); 6] = [
    ("pilote", "Établissement pilote, sans facturation"),
    ("essai", "Période d'essai"),
    ("actif", "En cours"),
    ("preavis", "En préavis"),
    ("suspendu", "Suspendu : lecture seule"),
    ("termine", "Terminé"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactureAbonnement {
    pub id: Uuid,
    /// « SCO-2027-0012 ».
    pub numero: String,
    pub libelle: String,
    pub avoir: bool,
    /// Vrai : annulée par un avoir.
    pub annulee: bool,
    pub emise_le: NaiveDate,
    pub echeance_le: NaiveDate,
    pub ttc_centimes: i64,
    pub payee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContratVue {
    pub etat: String,
    pub offre: Option<String>,
    pub debut_le: Option<NaiveDate>,
    pub fin_le: Option<NaiveDate>,
    pub preavis_le: Option<NaiveDate>,
    pub preavis_jours: i16,
    pub prix_centimes: Option<i64>,
    pub periodicite: Option<String>,
    /// `absent`, `en_cours` ou `signe`.
    pub sous_traitance: String,
    pub suspendu_motif: Option<String>,
    pub factures: Vec<FactureAbonnement>,
}

/// Montant de TVA arrondi au centime le plus proche.
pub fn tva(ht_centimes: i64, taux_centiemes: i64) -> i64 {
    (ht_centimes * taux_centiemes + 5_000) / 10_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_prerequis_vise_une_porte_connue_et_un_code_unique() {
        for (i, x) in PREREQUIS.iter().enumerate() {
            assert!(PORTES.iter().any(|(c, _, _)| *c == x.porte), "{}", x.code);
            assert!(
                !PREREQUIS[..i].iter().any(|y| y.code == x.code),
                "{}",
                x.code
            );
        }
        for (c, _, _) in PORTES {
            assert!(PREREQUIS.iter().any(|x| x.porte == c), "{c}");
        }
    }

    #[test]
    fn une_adresse_appartient_a_un_seul_module() {
        for (i, a) in MODULES.iter().enumerate() {
            for b in &MODULES[..i] {
                assert_ne!(a.code, b.code);
                assert!(
                    !a.api.iter().any(|x| b.api.contains(x)),
                    "{} et {}",
                    a.code,
                    b.code
                );
                assert!(
                    !a.web.iter().any(|x| b.web.contains(x)),
                    "{} et {}",
                    a.code,
                    b.code
                );
            }
        }
        assert_eq!(module_de_route("/cdi/prets").unwrap().code, "cdi");
        assert!(module_de_route("/eleves/1").is_none());
        assert_eq!(module_d_ecran("/web/cdi/mes-prets").unwrap().code, "cdi");
        assert!(module_d_ecran("/web/cdix").is_none());
        // Le cahier journal n'est pas pris pour une page du cahier de textes par un simple préfixe.
        assert_eq!(
            module_d_ecran("/web/cahier-journal").unwrap().code,
            "cahier"
        );
    }

    #[test]
    fn la_tva_s_arrondit_au_centime() {
        assert_eq!(
            (tva(10_000, 2000), tva(33, 2000), tva(0, 2000), tva(999, 0)),
            (20_00, 7, 0, 0)
        );
    }

    #[test]
    fn le_regime_reel_n_affiche_rien() {
        assert!(bandeau_regime("officiel").is_none());
        assert!(REGIMES
            .iter()
            .skip(1)
            .all(|(c, _)| bandeau_regime(c).is_some()));
    }

    #[test]
    fn un_module_n_attend_que_des_etapes_verifiees() {
        for m in MODULES {
            for e in etapes_du_module(m.code) {
                assert!(ETAPES.iter().any(|x| x.0 == *e && x.4), "{} : {e}", m.code);
            }
        }
    }

    #[test]
    fn dates_conseillees_avant_la_prochaine_rentree() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        assert_eq!(
            date_conseillee(DONNEES_REELLES, d(2026, 12, 26)),
            Some(d(2027, 6, 1))
        );
        assert_eq!(
            date_conseillee(OUVERT_PERSONNELS, d(2027, 7, 1)),
            Some(d(2027, 8, 25))
        );
        assert_eq!(date_conseillee(DONNEES_REELLES, d(2027, 7, 1)), None);
        assert_eq!(
            date_conseillee(OUVERT_FAMILLES, d(2027, 9, 1)),
            Some(d(2027, 9, 8))
        );
        assert_eq!(date_conseillee("autre", d(2027, 1, 1)), None);
    }

    #[test]
    fn un_ancien_reglage_se_lit_encore() {
        let r: ReglageMiseEnService =
            serde_json::from_str(r#"{"referent_numerique":null,"referent_support":null,"seuil_personnels":80,"relances_auto":true}"#).unwrap();
        assert_eq!(r, ReglageMiseEnService::default());
        assert!(INVITATIONS_JOURS
            .iter()
            .any(|(j, _)| *j == r.invitations_jours));
    }
}
