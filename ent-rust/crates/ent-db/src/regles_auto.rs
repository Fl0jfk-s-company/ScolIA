//! Socle 31, lot AU3a : **moteur de règles de l'établissement**, partie pure
//! (`docs/socles/31_AUTOMATISATIONS.md` §10 à §13).
//!
//! Une règle est une **délégation de vigilance, pas de décision** : elle crée des tâches pour des personnels, rien
//! d'autre (R-AU2). Ce module ne touche ni la base ni l'horloge : il décrit la forme d'une règle, les catalogues
//! fermés (déclencheurs, faits, effets), la validation à la rédaction et l'évaluation d'une cible. La persistance et la
//! production des effets sont dans `regles_auto_db.rs`.
//!
//! Garde-fous portés ici : aucun fait sensible (C3 et plus, R-AU6), au plus 5 conditions et 3 effets, « une fois par
//! cible et par période » obligatoire, plafond d'effets par jour, jours ouvrés, gel, idempotence par clé
//! `(version, cible, période)`. Aucun modèle de langage : l'explication « pourquoi » est fabriquée à partir des valeurs
//! lues, sans nom de personne.

use chrono::{Datelike, NaiveDate};
use std::collections::HashMap;
use uuid::Uuid;

/// Nombre maximal de conditions d'une règle (§10.1).
pub const CONDITIONS_MAX: usize = 5;
/// Nombre maximal d'effets d'une règle (§10.1).
pub const EFFETS_MAX: usize = 3;
/// Plafond d'effets par jour et par règle : défaut (§13.2) et borne haute.
pub const PLAFOND_JOUR_DEFAUT: u32 = 50;
pub const PLAFOND_JOUR_MAX: u32 = 500;
/// Longueur maximale du titre neutre d'une tâche produite par une règle.
pub const TITRE_MAX: usize = 100;
/// Au plus 20 tâches par jour issues des règles pour une même personne (§13.2).
pub const PLAFOND_DESTINATAIRE_JOUR: u32 = 20;

// ---------------------------------------------------------------------------------------------
// Valeurs et faits
// ---------------------------------------------------------------------------------------------

/// Valeur d'un fait ou seuil d'une condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Valeur {
    Entier(i64),
    Booleen(bool),
    Code(String),
}

impl Valeur {
    pub fn texte(&self) -> String {
        match self {
            Self::Entier(n) => n.to_string(),
            Self::Booleen(true) => "oui".into(),
            Self::Booleen(false) => "non".into(),
            Self::Code(c) => c.clone(),
        }
    }
    fn type_fait(&self) -> TypeFait {
        match self {
            Self::Entier(_) => TypeFait::Entier,
            Self::Booleen(_) => TypeFait::Booleen,
            Self::Code(_) => TypeFait::Code,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeFait {
    Entier,
    Booleen,
    Code,
}

/// Un fait ouvert aux règles, déclaré par son socle (§11.2).
#[derive(Clone, Copy, Debug)]
pub struct FaitDeclare {
    pub code: &'static str,
    pub socle: i16,
    pub libelle: &'static str,
    pub type_fait: TypeFait,
    /// Sensibilité C0 à C2 : **aucun fait C3 ou C4** n'est ouvert (R-AU6).
    pub sensibilite: u8,
    /// Le fait se calcule sur une fenêtre glissante de jours (retards sur 7 jours, par exemple).
    pub fenetre: bool,
}

const fn fait(
    code: &'static str,
    socle: i16,
    libelle: &'static str,
    type_fait: TypeFait,
    sensibilite: u8,
    fenetre: bool,
) -> FaitDeclare {
    FaitDeclare {
        code,
        socle,
        libelle,
        type_fait,
        sensibilite,
        fenetre,
    }
}

/// Catalogue fermé des faits ouverts (premiers socles : 2, 3, 7, 12, 16, 18, 20, 42).
pub const FAITS: &[FaitDeclare] = &[
    fait(
        "eleve.niveau",
        2,
        "Niveau de l'élève",
        TypeFait::Code,
        0,
        false,
    ),
    fait(
        "eleve.regime",
        2,
        "Régime de l'élève",
        TypeFait::Code,
        0,
        false,
    ),
    fait(
        "eleve.interne",
        2,
        "L'élève est interne",
        TypeFait::Booleen,
        0,
        false,
    ),
    fait(
        "eleve.majeur",
        2,
        "L'élève est majeur",
        TypeFait::Booleen,
        0,
        false,
    ),
    fait(
        "eleve.nouveau_cette_annee",
        2,
        "L'élève est nouveau cette année",
        TypeFait::Booleen,
        0,
        false,
    ),
    fait(
        "ins.jours_depuis_relance",
        3,
        "Jours depuis la dernière relance du dossier d'inscription",
        TypeFait::Entier,
        0,
        false,
    ),
    fait(
        "dos.pieces_manquantes",
        7,
        "Pièces manquantes au dossier",
        TypeFait::Entier,
        1,
        false,
    ),
    fait(
        "vs.retards_n_jours",
        12,
        "Retards sur la fenêtre",
        TypeFait::Entier,
        1,
        true,
    ),
    fait(
        "vs.absences_n_jours",
        12,
        "Absences sur la fenêtre",
        TypeFait::Entier,
        1,
        true,
    ),
    fait(
        "vs.demi_journees_non_justifiees_mois",
        12,
        "Demi-journées non justifiées dans le mois",
        TypeFait::Entier,
        1,
        false,
    ),
    fait(
        "fil.jours_sans_reponse",
        16,
        "Jours ouvrés sans réponse à un message de famille",
        TypeFait::Entier,
        1,
        false,
    ),
    fait(
        "formulaire.jours_avant_echeance",
        18,
        "Jours avant l'échéance d'un formulaire non rempli",
        TypeFait::Entier,
        0,
        false,
    ),
    fait(
        "cdt.travaux_non_rendus_n_jours",
        20,
        "Travaux non rendus sur la fenêtre",
        TypeFait::Entier,
        1,
        true,
    ),
    fait(
        "voyage.jours_avant_depart_sans_autorisation",
        42,
        "Jours avant le départ d'une sortie sans autorisation complète",
        TypeFait::Entier,
        1,
        false,
    ),
];

/// Faits **connus et refusés** (R-AU6) : santé, handicap, social, bourse, nationalité, adresse. Un fait de cette liste
/// n'entre jamais dans une règle, même si un socle voulait un jour l'exposer.
pub const FAITS_INTERDITS: &[&str] = &[
    "sante.pai",
    "sante.vaccin",
    "eleve.handicap",
    "eleve.boursier",
    "social.suivi",
    "eleve.nationalite",
    "foyer.adresse",
];

pub fn fait_declare(code: &str) -> Option<&'static FaitDeclare> {
    FAITS.iter().find(|f| f.code == code)
}

/// Le catalogue ne contient aucun fait sensible et aucun doublon (test de déclaration).
pub fn verifier_catalogue() -> Result<(), Vec<String>> {
    let mut fautes = Vec::new();
    for (i, f) in FAITS.iter().enumerate() {
        if f.sensibilite > 2 {
            fautes.push(format!(
                "{} : fait sensible (C3 ou plus) refusé (R-AU6)",
                f.code
            ));
        }
        if FAITS_INTERDITS.contains(&f.code) {
            fautes.push(format!("{} : fait interdit", f.code));
        }
        if FAITS[..i].iter().any(|g| g.code == f.code) {
            fautes.push(format!("{} : déclaré deux fois", f.code));
        }
        if f.type_fait != TypeFait::Entier && f.fenetre {
            fautes.push(format!(
                "{} : une fenêtre n'a de sens que pour un entier",
                f.code
            ));
        }
    }
    if fautes.is_empty() {
        Ok(())
    } else {
        Err(fautes)
    }
}

// ---------------------------------------------------------------------------------------------
// Déclencheurs et effets
// ---------------------------------------------------------------------------------------------

/// Forme d'un déclencheur : un événement du socle, ou une échéance de calendrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormeDeclencheur {
    Evenement,
    Calendrier,
}

/// Un déclencheur ouvert aux règles (§11.1). Le branchement à l'outbox (type d'événement réel) se fait à AU3b.
#[derive(Clone, Copy, Debug)]
pub struct DeclencheurDeclare {
    pub code: &'static str,
    pub socle: i16,
    pub libelle: &'static str,
    pub forme: FormeDeclencheur,
}

pub const DECLENCHEURS: &[DeclencheurDeclare] = &[
    DeclencheurDeclare {
        code: "eleve.inscrit",
        socle: 2,
        libelle: "Un élève est inscrit",
        forme: FormeDeclencheur::Evenement,
    },
    DeclencheurDeclare {
        code: "inscription.dossier_incomplet",
        socle: 3,
        libelle: "Un dossier d'inscription reste incomplet",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "document.piece_expiree",
        socle: 7,
        libelle: "Une pièce expire ou est expirée",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "vs.absence_enregistree",
        socle: 12,
        libelle: "Une absence est enregistrée",
        forme: FormeDeclencheur::Evenement,
    },
    DeclencheurDeclare {
        code: "vs.retard_enregistre",
        socle: 12,
        libelle: "Un retard est enregistré",
        forme: FormeDeclencheur::Evenement,
    },
    DeclencheurDeclare {
        code: "messagerie.sans_reponse",
        socle: 16,
        libelle: "Un message de famille attend une réponse",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "formulaire.echeance_proche",
        socle: 18,
        libelle: "Un formulaire n'est pas rempli à l'approche de l'échéance",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "voyage.depart_proche",
        socle: 42,
        libelle: "Une sortie approche sans autorisation complète",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "calendrier.jour_ouvre",
        socle: 31,
        libelle: "Chaque jour ouvré",
        forme: FormeDeclencheur::Calendrier,
    },
    DeclencheurDeclare {
        code: "calendrier.lundi",
        socle: 31,
        libelle: "Chaque lundi",
        forme: FormeDeclencheur::Calendrier,
    },
];

pub fn declencheur_declare(code: &str) -> Option<&'static DeclencheurDeclare> {
    DECLENCHEURS.iter().find(|d| d.code == code)
}

/// Effets ouverts aux règles (§11.3). **Absents par principe** : écrire dans un domaine, sanctionner, envoyer à une
/// famille ou un élève, publier, exporter, changer un droit, supprimer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeEffet {
    TacheCreer,
    InformationInterne,
    BrouillonPreparer,
    SuiviAjouter,
    RappelPlanifier,
}

impl CodeEffet {
    pub fn code(self) -> &'static str {
        match self {
            Self::TacheCreer => "tache.creer",
            Self::InformationInterne => "information.interne",
            Self::BrouillonPreparer => "brouillon.preparer",
            Self::SuiviAjouter => "suivi.ajouter",
            Self::RappelPlanifier => "rappel.planifier",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "tache.creer" => Self::TacheCreer,
            "information.interne" => Self::InformationInterne,
            "brouillon.preparer" => Self::BrouillonPreparer,
            "suivi.ajouter" => Self::SuiviAjouter,
            "rappel.planifier" => Self::RappelPlanifier,
            _ => return None,
        })
    }
    /// Ouverts : créer une tâche et informer en interne (les autres arrivent avec AU7 et AU8).
    pub fn ouvert(self) -> bool {
        matches!(self, Self::TacheCreer | Self::InformationInterne)
    }
    pub fn libelle(self) -> &'static str {
        match self {
            Self::TacheCreer => "créer une tâche",
            Self::InformationInterne => "envoyer une information interne",
            Self::BrouillonPreparer => "préparer une carte à confirmer",
            Self::SuiviAjouter => "ajouter à une liste de suivi",
            Self::RappelPlanifier => "planifier un rappel",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Forme d'une règle
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operateur {
    Egal,
    Different,
    Sup,
    SupEgal,
    Inf,
    InfEgal,
}

impl Operateur {
    pub fn code(self) -> &'static str {
        match self {
            Self::Egal => "eq",
            Self::Different => "ne",
            Self::Sup => "gt",
            Self::SupEgal => "ge",
            Self::Inf => "lt",
            Self::InfEgal => "le",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "eq" => Self::Egal,
            "ne" => Self::Different,
            "gt" => Self::Sup,
            "ge" => Self::SupEgal,
            "lt" => Self::Inf,
            "le" => Self::InfEgal,
            _ => return None,
        })
    }
    fn symbole(self) -> &'static str {
        match self {
            Self::Egal => "=",
            Self::Different => "≠",
            Self::Sup => ">",
            Self::SupEgal => "≥",
            Self::Inf => "<",
            Self::InfEgal => "≤",
        }
    }
    /// Seuls l'égalité et la différence valent pour un booléen ou un code.
    fn ordre(self) -> bool {
        !matches!(self, Self::Egal | Self::Different)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    pub fait: String,
    pub operateur: Operateur,
    pub valeur: Valeur,
    /// Fenêtre glissante en jours, pour les faits qui en acceptent une.
    pub fenetre_jours: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Population {
    Tous,
    Niveau(String),
    Regime(String),
    Internes,
}

impl Population {
    pub fn type_code(&self) -> &'static str {
        match self {
            Self::Tous => "tous",
            Self::Niveau(_) => "niveau",
            Self::Regime(_) => "regime",
            Self::Internes => "internes",
        }
    }
    pub fn valeur(&self) -> Option<&str> {
        match self {
            Self::Niveau(v) | Self::Regime(v) => Some(v),
            _ => None,
        }
    }
    pub fn depuis(type_code: &str, valeur: Option<&str>) -> Option<Self> {
        Some(match (type_code, valeur) {
            ("tous", None) => Self::Tous,
            ("internes", None) => Self::Internes,
            ("niveau", Some(v)) => Self::Niveau(v.to_string()),
            ("regime", Some(v)) => Self::Regime(v.to_string()),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodeLimite {
    Jour,
    Semaine,
    Mois,
}

impl PeriodeLimite {
    pub fn code(self) -> &'static str {
        match self {
            Self::Jour => "jour",
            Self::Semaine => "semaine",
            Self::Mois => "mois",
        }
    }
    pub fn depuis_code(c: &str) -> Option<Self> {
        Some(match c {
            "jour" => Self::Jour,
            "semaine" => Self::Semaine,
            "mois" => Self::Mois,
            _ => return None,
        })
    }
    /// Clé de période : deux dates de la même période donnent la même clé (idempotence « une fois par cible et par
    /// période »). La semaine est la semaine ISO.
    pub fn cle(self, jour: NaiveDate) -> String {
        match self {
            Self::Jour => jour.format("%Y-%m-%d").to_string(),
            Self::Semaine => {
                let w = jour.iso_week();
                format!("{}-S{:02}", w.year(), w.week())
            }
            Self::Mois => jour.format("%Y-%m").to_string(),
        }
    }
    fn libelle(self) -> &'static str {
        match self {
            Self::Jour => "jour",
            Self::Semaine => "semaine",
            Self::Mois => "mois",
        }
    }
}

/// Destinataire d'un effet : une **fonction** (de préférence) ou une personne nommée, signalée comme telle (§10.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DestinataireRegle {
    /// La direction (file des décisions).
    Direction,
    /// Un compte nommé : permis, mais signalé (la personne part un jour).
    Compte(Uuid),
}

impl DestinataireRegle {
    pub fn type_code(&self) -> &'static str {
        match self {
            Self::Direction => "direction",
            Self::Compte(_) => "compte",
        }
    }
    pub fn compte(&self) -> Option<Uuid> {
        match self {
            Self::Compte(c) => Some(*c),
            Self::Direction => None,
        }
    }
    pub fn depuis(type_code: &str, compte: Option<Uuid>) -> Option<Self> {
        Some(match (type_code, compte) {
            ("direction", None) => Self::Direction,
            ("compte", Some(c)) => Self::Compte(c),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effet {
    pub code: CodeEffet,
    pub destinataire: DestinataireRegle,
    /// Titre **neutre** fixé par la règle : jamais de nom d'élève (le contrôle est à la validation).
    pub titre: String,
    pub echeance_jours: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Regle {
    pub declencheur: String,
    pub population: Population,
    pub conditions: Vec<Condition>,
    /// « Au moins N parmi ces conditions » ; absent : toutes (ET).
    pub au_moins: Option<u8>,
    /// N'agir que les jours ouvrés.
    pub jours_ouvres_seulement: bool,
    pub effets: Vec<Effet>,
    /// Une fois par cible et par période : **obligatoire** (anti-rafale, §13.2).
    pub une_fois_par: PeriodeLimite,
    pub plafond_jour: u32,
}

// ---------------------------------------------------------------------------------------------
// Validation à la rédaction
// ---------------------------------------------------------------------------------------------

/// Le titre neutre d'une tâche : une ligne, sans chiffre isolé suspect ni caractère de contrôle, de longueur bornée.
/// Un nom d'élève ne peut pas être détecté par un programme : la validatrice le relit (§12.2) ; on refuse au moins les
/// formes qui ressemblent à une donnée (adresse électronique, numéro).
pub fn titre_neutre_valide(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty()
        && t.chars().count() <= TITRE_MAX
        && !t.chars().any(char::is_control)
        && !t.contains('@')
        && !t.contains('{')
        && !t.contains('}')
        && t.chars().filter(char::is_ascii_digit).count() < 4
}

/// Toutes les fautes de la règle (jamais seulement la première).
pub fn valider(r: &Regle) -> Result<(), Vec<String>> {
    let mut f: Vec<String> = Vec::new();
    if declencheur_declare(&r.declencheur).is_none() {
        f.push(format!("déclencheur inconnu : {}", r.declencheur));
    }
    if r.conditions.len() > CONDITIONS_MAX {
        f.push(format!("au plus {CONDITIONS_MAX} conditions"));
    }
    if let Some(n) = r.au_moins {
        if n == 0 || usize::from(n) > r.conditions.len() {
            f.push("« au moins N » : N doit être entre 1 et le nombre de conditions".into());
        }
    }
    for c in &r.conditions {
        if FAITS_INTERDITS.contains(&c.fait.as_str()) {
            f.push(format!(
                "fait réservé, refusé dans une règle (R-AU6) : {}",
                c.fait
            ));
            continue;
        }
        let Some(d) = fait_declare(&c.fait) else {
            f.push(format!("fait inconnu : {}", c.fait));
            continue;
        };
        if d.sensibilite > 2 {
            f.push(format!("fait sensible refusé (R-AU6) : {}", c.fait));
        }
        if c.valeur.type_fait() != d.type_fait {
            f.push(format!("{} : la valeur n'a pas le type du fait", c.fait));
        } else if d.type_fait != TypeFait::Entier && c.operateur.ordre() {
            f.push(format!("{} : seuls = et ≠ valent pour ce fait", c.fait));
        }
        match (c.fenetre_jours, d.fenetre) {
            (Some(0), _) => f.push(format!("{} : la fenêtre est d'au moins un jour", c.fait)),
            (Some(n), true) if n > 366 => f.push(format!(
                "{} : fenêtre trop longue (366 jours au plus)",
                c.fait
            )),
            (Some(_), false) => f.push(format!("{} : ce fait n'a pas de fenêtre", c.fait)),
            (None, true) => f.push(format!("{} : fenêtre à préciser", c.fait)),
            _ => {}
        }
        if let Valeur::Entier(n) = c.valeur {
            if !(-100_000..=100_000).contains(&n) {
                f.push(format!("{} : seuil hors bornes", c.fait));
            }
        }
    }
    match &r.population {
        Population::Niveau(v) | Population::Regime(v)
            if v.is_empty() || v.chars().count() > 40 || v.chars().any(char::is_control) =>
        {
            f.push("population : valeur invalide".into());
        }
        _ => {}
    }
    if r.effets.is_empty() {
        f.push("au moins un effet".into());
    }
    if r.effets.len() > EFFETS_MAX {
        f.push(format!("au plus {EFFETS_MAX} effets"));
    }
    for e in &r.effets {
        if !e.code.ouvert() {
            f.push(format!("effet pas encore ouvert : {}", e.code.code()));
        }
        if !titre_neutre_valide(&e.titre) {
            f.push("titre de tâche : neutre, une ligne, sans adresse ni numéro, 100 caractères au plus".into());
        }
        if matches!(e.echeance_jours, Some(0) | Some(366..)) {
            f.push("échéance : de 1 à 365 jours".into());
        }
    }
    if r.plafond_jour == 0 || r.plafond_jour > PLAFOND_JOUR_MAX {
        f.push(format!("plafond par jour : de 1 à {PLAFOND_JOUR_MAX}"));
    }
    if f.is_empty() {
        Ok(())
    } else {
        Err(f)
    }
}

// ---------------------------------------------------------------------------------------------
// Évaluation d'une cible
// ---------------------------------------------------------------------------------------------

/// Lecture des faits : fournie par les ports des socles (lecture seule, contexte système de l'établissement).
pub trait LecteurFaits: Send + Sync {
    fn lire(&self, fait: &str, fenetre_jours: Option<u16>) -> Option<Valeur>;
}

/// Faits en mémoire (tests, simulation).
#[derive(Default)]
pub struct FaitsEnMemoire(pub HashMap<(String, Option<u16>), Valeur>);

impl FaitsEnMemoire {
    pub fn avec(mut self, fait: &str, fenetre: Option<u16>, v: Valeur) -> Self {
        self.0.insert((fait.to_string(), fenetre), v);
        self
    }
}

impl LecteurFaits for FaitsEnMemoire {
    fn lire(&self, fait: &str, fenetre: Option<u16>) -> Option<Valeur> {
        self.0.get(&(fait.to_string(), fenetre)).cloned()
    }
}

/// Résultat codé d'une exécution (§13.1). Aucun texte libre : le journal ne contient pas de donnée personnelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resultat {
    ConditionsNonRemplies,
    HorsPopulation,
    HorsFenetre,
    DejaFaitPeriode,
    Plafond,
    Gel,
    EffetsProduits,
    Erreur,
}

impl Resultat {
    pub fn code(self) -> &'static str {
        match self {
            Self::ConditionsNonRemplies => "conditions_non_remplies",
            Self::HorsPopulation => "hors_population",
            Self::HorsFenetre => "hors_fenetre",
            Self::DejaFaitPeriode => "deja_fait_periode",
            Self::Plafond => "plafond",
            Self::Gel => "gel",
            Self::EffetsProduits => "effets_produits",
            Self::Erreur => "erreur",
        }
    }
}

/// Ce que l'évaluation a besoin de savoir de l'instant et de l'état de l'établissement.
pub struct Contexte<'a> {
    pub declencheur: &'a str,
    /// Jour local de l'établissement.
    pub jour: NaiveDate,
    pub jour_ouvre: bool,
    /// Gel de la règle, de l'automatisme ou général : rien ne se produit, tout se journalise.
    pub gel: bool,
    /// Une exécution de cette version a déjà produit ses effets pour cette cible et cette période.
    pub deja_fait_periode: bool,
    /// Effets déjà produits aujourd'hui par cette règle.
    pub effets_du_jour: u32,
    pub faits: &'a dyn LecteurFaits,
}

/// Un fait lu pendant l'évaluation, tel qu'il sera journalisé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaitLu {
    pub fait: String,
    pub fenetre_jours: Option<u16>,
    pub valeur: Valeur,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub resultat: Resultat,
    pub faits_lus: Vec<FaitLu>,
    /// Explication lisible, sans nom de personne : « retards sur 7 jours = 3 (seuil ≥ 3) ».
    pub pourquoi: String,
    /// Clé de période de l'idempotence.
    pub periode: String,
}

fn comparer(op: Operateur, lu: &Valeur, seuil: &Valeur) -> Option<bool> {
    match (lu, seuil) {
        (Valeur::Entier(a), Valeur::Entier(b)) => Some(match op {
            Operateur::Egal => a == b,
            Operateur::Different => a != b,
            Operateur::Sup => a > b,
            Operateur::SupEgal => a >= b,
            Operateur::Inf => a < b,
            Operateur::InfEgal => a <= b,
        }),
        (a, b) if a.type_fait() == b.type_fait() && !op.ordre() => Some(match op {
            Operateur::Egal => a == b,
            _ => a != b,
        }),
        _ => None,
    }
}

fn phrase_condition(c: &Condition, lu: &Valeur) -> String {
    let libelle = fait_declare(&c.fait).map_or(c.fait.as_str(), |d| d.libelle);
    let fenetre = c
        .fenetre_jours
        .map(|n| format!(" sur {n} jours"))
        .unwrap_or_default();
    format!(
        "{libelle}{fenetre} = {} (seuil {} {})",
        lu.texte(),
        c.operateur.symbole(),
        c.valeur.texte()
    )
}

/// Évalue une règle **déjà validée** pour une cible. Ordre : gel, population, fenêtre, déjà fait, plafond, conditions.
/// La population se lit dans les faits (`eleve.niveau`, `eleve.regime`, `eleve.interne`) : un fait absent est une
/// erreur, jamais un « hors population » silencieux.
pub fn evaluer(r: &Regle, ctx: &Contexte<'_>) -> Decision {
    let periode = r.une_fois_par.cle(ctx.jour);
    let mut faits_lus: Vec<FaitLu> = Vec::new();
    let fin = |resultat: Resultat, pourquoi: String, faits_lus: Vec<FaitLu>| Decision {
        resultat,
        faits_lus,
        pourquoi,
        periode: periode.clone(),
    };

    if ctx.gel {
        return fin(
            Resultat::Gel,
            "Gel en vigueur : rien n'est produit.".into(),
            faits_lus,
        );
    }
    if ctx.declencheur != r.declencheur {
        return fin(
            Resultat::Erreur,
            "Déclencheur différent de celui de la règle.".into(),
            faits_lus,
        );
    }

    // Population.
    let (fait_pop, attendu): (Option<&str>, Option<Valeur>) = match &r.population {
        Population::Tous => (None, None),
        Population::Niveau(v) => (Some("eleve.niveau"), Some(Valeur::Code(v.clone()))),
        Population::Regime(v) => (Some("eleve.regime"), Some(Valeur::Code(v.clone()))),
        Population::Internes => (Some("eleve.interne"), Some(Valeur::Booleen(true))),
    };
    if let (Some(code), Some(attendu)) = (fait_pop, attendu) {
        match ctx.faits.lire(code, None) {
            None => {
                return fin(
                    Resultat::Erreur,
                    format!("Fait indisponible : {code}."),
                    faits_lus,
                )
            }
            Some(lu) => {
                faits_lus.push(FaitLu {
                    fait: code.into(),
                    fenetre_jours: None,
                    valeur: lu.clone(),
                });
                if lu != attendu {
                    return fin(
                        Resultat::HorsPopulation,
                        "La cible n'est pas dans la population de la règle.".into(),
                        faits_lus,
                    );
                }
            }
        }
    }

    if r.jours_ouvres_seulement && !ctx.jour_ouvre {
        return fin(
            Resultat::HorsFenetre,
            "Hors des jours ouvrés.".into(),
            faits_lus,
        );
    }
    if ctx.deja_fait_periode {
        return fin(
            Resultat::DejaFaitPeriode,
            format!(
                "Déjà fait pour cette cible ce/cette {}.",
                r.une_fois_par.libelle()
            ),
            faits_lus,
        );
    }
    if ctx.effets_du_jour >= r.plafond_jour {
        return fin(
            Resultat::Plafond,
            format!("Plafond de {} effets par jour atteint.", r.plafond_jour),
            faits_lus,
        );
    }

    // Conditions.
    let mut remplies = 0usize;
    let mut phrases: Vec<String> = Vec::new();
    for c in &r.conditions {
        let Some(lu) = ctx.faits.lire(&c.fait, c.fenetre_jours) else {
            return fin(
                Resultat::Erreur,
                format!("Fait indisponible : {}.", c.fait),
                faits_lus,
            );
        };
        faits_lus.push(FaitLu {
            fait: c.fait.clone(),
            fenetre_jours: c.fenetre_jours,
            valeur: lu.clone(),
        });
        match comparer(c.operateur, &lu, &c.valeur) {
            None => {
                return fin(
                    Resultat::Erreur,
                    format!("Valeur de type inattendu : {}.", c.fait),
                    faits_lus,
                )
            }
            Some(ok) => {
                if ok {
                    remplies += 1;
                }
                phrases.push(phrase_condition(c, &lu));
            }
        }
    }
    let requis = r.au_moins.map_or(r.conditions.len(), usize::from);
    if remplies < requis {
        return fin(
            Resultat::ConditionsNonRemplies,
            format!(
                "{remplies} condition(s) remplie(s) sur {requis} requise(s) : {}.",
                phrases.join(" ; ")
            ),
            faits_lus,
        );
    }
    let pourquoi = if phrases.is_empty() {
        "Aucune condition : la règle s'applique à toute la population.".to_string()
    } else {
        format!("{}.", phrases.join(" ; "))
    };
    fin(Resultat::EffetsProduits, pourquoi, faits_lus)
}

/// La règle en français, fabriquée à partir de sa structure (jamais par un modèle, §12.2).
pub fn en_francais(r: &Regle) -> String {
    let declencheur =
        declencheur_declare(&r.declencheur).map_or(r.declencheur.as_str(), |d| d.libelle);
    let population = match &r.population {
        Population::Tous => "pour tous les élèves".to_string(),
        Population::Niveau(v) => format!("pour les élèves du niveau {v}"),
        Population::Regime(v) => format!("pour les élèves au régime {v}"),
        Population::Internes => "pour les élèves internes".to_string(),
    };
    let conditions = if r.conditions.is_empty() {
        "sans autre condition".to_string()
    } else {
        let liste: Vec<String> = r
            .conditions
            .iter()
            .map(|c| {
                let libelle = fait_declare(&c.fait).map_or(c.fait.as_str(), |d| d.libelle);
                let fenetre = c
                    .fenetre_jours
                    .map(|n| format!(" sur {n} jours"))
                    .unwrap_or_default();
                format!(
                    "{libelle}{fenetre} {} {}",
                    c.operateur.symbole(),
                    c.valeur.texte()
                )
            })
            .collect();
        match r.au_moins {
            Some(n) => format!(
                "si au moins {n} de ces conditions sont remplies : {}",
                liste.join(" ; ")
            ),
            None => format!("si {}", liste.join(" et ")),
        }
    };
    let jours = if r.jours_ouvres_seulement {
        ", les jours ouvrés seulement"
    } else {
        ""
    };
    let effets: Vec<String> = r
        .effets
        .iter()
        .map(|e| {
            let qui = match &e.destinataire {
                DestinataireRegle::Direction => "la direction".to_string(),
                DestinataireRegle::Compte(_) => "une personne désignée (nominative)".to_string(),
            };
            format!("{} « {} » pour {qui}", e.code.libelle(), e.titre.trim())
        })
        .collect();
    format!(
        "Quand : {declencheur}, {population}, {conditions}{jours}. Alors : {}. Une fois par élève et par {}, au plus {} effets par jour.",
        effets.join(" ; "),
        r.une_fois_par.libelle(),
        r.plafond_jour,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    /// RC-03 : trois retards sur 7 jours, au collège, tâche pour la direction, une fois par semaine.
    fn rc03() -> Regle {
        Regle {
            declencheur: "vs.retard_enregistre".into(),
            population: Population::Niveau("6E".into()),
            conditions: vec![Condition {
                fait: "vs.retards_n_jours".into(),
                operateur: Operateur::SupEgal,
                valeur: Valeur::Entier(3),
                fenetre_jours: Some(7),
            }],
            au_moins: None,
            jours_ouvres_seulement: true,
            effets: vec![Effet {
                code: CodeEffet::TacheCreer,
                destinataire: DestinataireRegle::Direction,
                titre: "Échanger avec l'élève sur ses retards".into(),
                echeance_jours: Some(7),
            }],
            une_fois_par: PeriodeLimite::Semaine,
            plafond_jour: PLAFOND_JOUR_DEFAUT,
        }
    }

    fn ctx<'a>(faits: &'a dyn LecteurFaits) -> Contexte<'a> {
        Contexte {
            declencheur: "vs.retard_enregistre",
            jour: jour("2026-12-07"),
            jour_ouvre: true,
            gel: false,
            deja_fait_periode: false,
            effets_du_jour: 0,
            faits,
        }
    }

    fn faits(retards: i64) -> FaitsEnMemoire {
        FaitsEnMemoire::default()
            .avec("eleve.niveau", None, Valeur::Code("6E".into()))
            .avec("vs.retards_n_jours", Some(7), Valeur::Entier(retards))
    }

    #[test]
    fn le_catalogue_est_sain_et_sans_fait_sensible() {
        verifier_catalogue().unwrap();
        for c in FAITS_INTERDITS {
            assert!(fait_declare(c).is_none(), "{c}");
        }
    }

    #[test]
    fn la_regle_d_exemple_est_valide_et_s_explique_en_francais() {
        valider(&rc03()).unwrap();
        let t = en_francais(&rc03());
        assert!(t.contains("Un retard est enregistré"), "{t}");
        assert!(t.contains("niveau 6E"), "{t}");
        assert!(t.contains("sur 7 jours ≥ 3"), "{t}");
        assert!(t.contains("Une fois par élève et par semaine"), "{t}");
    }

    #[test]
    fn un_fait_sensible_ou_inconnu_est_refuse() {
        for code in [
            "sante.pai",
            "eleve.boursier",
            "eleve.handicap",
            "foyer.adresse",
            "inexistant.fait",
        ] {
            let mut r = rc03();
            r.conditions[0] = Condition {
                fait: code.into(),
                operateur: Operateur::Egal,
                valeur: Valeur::Booleen(true),
                fenetre_jours: None,
            };
            let e = valider(&r).unwrap_err().join("|");
            assert!(e.contains(code), "{code} : {e}");
        }
    }

    #[test]
    fn les_bornes_de_la_forme_sont_tenues() {
        let mut r = rc03();
        r.conditions = vec![r.conditions[0].clone(); 6];
        assert!(valider(&r)
            .unwrap_err()
            .join("|")
            .contains("au plus 5 conditions"));
        let mut r = rc03();
        r.effets = vec![r.effets[0].clone(); 4];
        assert!(valider(&r)
            .unwrap_err()
            .join("|")
            .contains("au plus 3 effets"));
        let mut r = rc03();
        r.effets.clear();
        assert!(valider(&r).is_err());
        let mut r = rc03();
        r.plafond_jour = 0;
        assert!(valider(&r).is_err());
        r.plafond_jour = PLAFOND_JOUR_MAX + 1;
        assert!(valider(&r).is_err());
        let mut r = rc03();
        r.au_moins = Some(2);
        assert!(valider(&r).is_err());
        r.au_moins = Some(1);
        valider(&r).unwrap();
        let mut r = rc03();
        r.declencheur = "inconnu".into();
        assert!(valider(&r).is_err());
    }

    #[test]
    fn fenetre_obligatoire_ou_interdite_selon_le_fait() {
        let mut r = rc03();
        r.conditions[0].fenetre_jours = None;
        assert!(valider(&r)
            .unwrap_err()
            .join("|")
            .contains("fenêtre à préciser"));
        let mut r = rc03();
        r.conditions[0] = Condition {
            fait: "dos.pieces_manquantes".into(),
            operateur: Operateur::Sup,
            valeur: Valeur::Entier(0),
            fenetre_jours: Some(7),
        };
        assert!(valider(&r)
            .unwrap_err()
            .join("|")
            .contains("pas de fenêtre"));
        r.conditions[0].fenetre_jours = None;
        valider(&r).unwrap();
    }

    #[test]
    fn les_effets_non_ouverts_et_les_titres_non_neutres_sont_refuses() {
        let mut r = rc03();
        r.effets[0].code = CodeEffet::BrouillonPreparer;
        assert!(valider(&r)
            .unwrap_err()
            .join("|")
            .contains("pas encore ouvert"));
        for titre in [
            "",
            "  ",
            "Écrire à jean@exemple.fr",
            "Appeler le 0612345678",
            "ligne\nbis",
            "Bonjour {prenom}",
            &"x".repeat(101),
        ] {
            let mut r = rc03();
            r.effets[0].titre = titre.into();
            assert!(valider(&r).is_err(), "{titre:?}");
        }
    }

    #[test]
    fn type_de_valeur_et_operateur_coherents() {
        let mut r = rc03();
        r.conditions[0] = Condition {
            fait: "eleve.interne".into(),
            operateur: Operateur::Sup,
            valeur: Valeur::Booleen(true),
            fenetre_jours: None,
        };
        assert!(valider(&r).unwrap_err().join("|").contains("seuls = et ≠"));
        r.conditions[0] = Condition {
            fait: "eleve.interne".into(),
            operateur: Operateur::Egal,
            valeur: Valeur::Entier(1),
            fenetre_jours: None,
        };
        assert!(valider(&r).unwrap_err().join("|").contains("type du fait"));
    }

    #[test]
    fn trois_retards_produisent_l_effet_et_deux_non() {
        let f = faits(3);
        let d = evaluer(&rc03(), &ctx(&f));
        assert_eq!(d.resultat, Resultat::EffetsProduits);
        assert_eq!(d.periode, "2026-S50");
        assert!(d.pourquoi.contains("= 3 (seuil ≥ 3)"), "{}", d.pourquoi);
        assert_eq!(d.faits_lus.len(), 2);
        let f = faits(2);
        let d = evaluer(&rc03(), &ctx(&f));
        assert_eq!(d.resultat, Resultat::ConditionsNonRemplies);
    }

    #[test]
    fn population_fenetre_idempotence_plafond_et_gel_sont_respectes() {
        let f = faits(5);
        // Hors population.
        let autre = FaitsEnMemoire::default()
            .avec("eleve.niveau", None, Valeur::Code("3E".into()))
            .avec("vs.retards_n_jours", Some(7), Valeur::Entier(9));
        assert_eq!(
            evaluer(&rc03(), &ctx(&autre)).resultat,
            Resultat::HorsPopulation
        );
        // Jour non ouvré.
        let mut c = ctx(&f);
        c.jour_ouvre = false;
        assert_eq!(evaluer(&rc03(), &c).resultat, Resultat::HorsFenetre);
        // Déjà fait dans la période.
        let mut c = ctx(&f);
        c.deja_fait_periode = true;
        assert_eq!(evaluer(&rc03(), &c).resultat, Resultat::DejaFaitPeriode);
        // Plafond.
        let mut c = ctx(&f);
        c.effets_du_jour = PLAFOND_JOUR_DEFAUT;
        assert_eq!(evaluer(&rc03(), &c).resultat, Resultat::Plafond);
        // Gel : prioritaire sur tout.
        let mut c = ctx(&f);
        c.gel = true;
        assert_eq!(evaluer(&rc03(), &c).resultat, Resultat::Gel);
        // Mauvais déclencheur.
        let mut c = ctx(&f);
        c.declencheur = "vs.absence_enregistree";
        assert_eq!(evaluer(&rc03(), &c).resultat, Resultat::Erreur);
    }

    #[test]
    fn un_fait_indisponible_est_une_erreur_jamais_un_silence() {
        let vide = FaitsEnMemoire::default();
        assert_eq!(evaluer(&rc03(), &ctx(&vide)).resultat, Resultat::Erreur);
        let sans_retards =
            FaitsEnMemoire::default().avec("eleve.niveau", None, Valeur::Code("6E".into()));
        assert_eq!(
            evaluer(&rc03(), &ctx(&sans_retards)).resultat,
            Resultat::Erreur
        );
    }

    #[test]
    fn au_moins_n_parmi_les_conditions() {
        let mut r = rc03();
        r.population = Population::Tous;
        r.conditions.push(Condition {
            fait: "vs.absences_n_jours".into(),
            operateur: Operateur::SupEgal,
            valeur: Valeur::Entier(2),
            fenetre_jours: Some(14),
        });
        r.au_moins = Some(1);
        valider(&r).unwrap();
        let f = FaitsEnMemoire::default()
            .avec("vs.retards_n_jours", Some(7), Valeur::Entier(0))
            .avec("vs.absences_n_jours", Some(14), Valeur::Entier(2));
        assert_eq!(evaluer(&r, &ctx(&f)).resultat, Resultat::EffetsProduits);
        r.au_moins = None;
        assert_eq!(
            evaluer(&r, &ctx(&f)).resultat,
            Resultat::ConditionsNonRemplies
        );
    }

    #[test]
    fn la_cle_de_periode_regroupe_les_jours_d_une_meme_periode() {
        let lundi = jour("2026-12-07");
        let dimanche = jour("2026-12-13");
        assert_eq!(
            PeriodeLimite::Semaine.cle(lundi),
            PeriodeLimite::Semaine.cle(dimanche)
        );
        assert_ne!(
            PeriodeLimite::Semaine.cle(dimanche),
            PeriodeLimite::Semaine.cle(jour("2026-12-14"))
        );
        assert_eq!(PeriodeLimite::Mois.cle(lundi), "2026-12");
        assert_eq!(PeriodeLimite::Jour.cle(lundi), "2026-12-07");
        // Fin d'année : la semaine ISO appartient à l'année ISO.
        assert_eq!(PeriodeLimite::Semaine.cle(jour("2026-12-31")), "2026-S53");
        assert_eq!(PeriodeLimite::Semaine.cle(jour("2027-01-01")), "2026-S53");
    }

    #[test]
    fn les_codes_d_enumerations_font_l_aller_retour() {
        for e in [
            CodeEffet::TacheCreer,
            CodeEffet::InformationInterne,
            CodeEffet::BrouillonPreparer,
            CodeEffet::SuiviAjouter,
            CodeEffet::RappelPlanifier,
        ] {
            assert_eq!(CodeEffet::depuis_code(e.code()), Some(e));
        }
        for o in [
            Operateur::Egal,
            Operateur::Different,
            Operateur::Sup,
            Operateur::SupEgal,
            Operateur::Inf,
            Operateur::InfEgal,
        ] {
            assert_eq!(Operateur::depuis_code(o.code()), Some(o));
        }
        for p in [
            PeriodeLimite::Jour,
            PeriodeLimite::Semaine,
            PeriodeLimite::Mois,
        ] {
            assert_eq!(PeriodeLimite::depuis_code(p.code()), Some(p));
        }
        for p in [
            Population::Tous,
            Population::Internes,
            Population::Niveau("6E".into()),
            Population::Regime("DP".into()),
        ] {
            assert_eq!(Population::depuis(p.type_code(), p.valeur()), Some(p));
        }
        let u = Uuid::new_v4();
        for d in [DestinataireRegle::Direction, DestinataireRegle::Compte(u)] {
            assert_eq!(
                DestinataireRegle::depuis(d.type_code(), d.compte()),
                Some(d)
            );
        }
        assert_eq!(Population::depuis("niveau", None), None);
        assert_eq!(CodeEffet::depuis_code("famille.envoyer"), None);
    }
}
