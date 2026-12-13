//! Orchestrateur du cœur IA, **sans réseau ni base** (socle 30, lot CH4a). Il enchaîne, **dans la requête HTTP de l'appelant** (jamais
//! dans une tâche détachée : le contexte de droits serait perdu, `ROLES_ET_DROITS.md` limite R2) :
//!
//! 1. les lectures de capacités de la tâche, dans l'ordre du registre, dans la limite de son budget ;
//! 2. si la décision de la politique ([`crate::politique::decider`]) est « avec modèle », **un** appel au fournisseur sur la fiche de
//!    contexte construite à partir des seules vues renvoyées ; sinon, ou si le modèle est indisponible et que la tâche est dégradable,
//!    la réponse déterministe (R-CH3 : le déterministe d'abord ; R-CH25 : le modèle coupé ne coupe pas le déterministe).
//!
//! Dépassement de budget (capacités, durée) : **réponse partielle annoncée**, pas d'erreur. Une panne du fournisseur n'est jamais
//! décrite à l'utilisateur (R-CH13) : la sortie ne porte qu'un motif neutre.
//!
//! L'orchestrateur n'exécute **jamais** une commande : celles-ci passent par un brouillon que la personne confirme (CH3b). Les droits et
//! la portée sont ceux de l'appelant, portés par l'[`Executeur`] qu'il fournit ; le cœur n'y ajoute rien.
//!
//! La minimisation du contexte, la pseudonymisation et la validation de la sortie sont le lot CH4b : ici, la fiche de contexte est le
//! texte des vues, tel que rendu par les socles propriétaires.

use crate::capacite::Capacite;
use crate::contexte::{self, RefusContexte};
use crate::encadrement::{consigne_donnees, detecter_instruction, encadrer, nonce_valide};
use crate::fournisseur::{Fournisseur, MessageModele, RequeteModele, RoleModele};
use crate::identifiants::masquer;
use crate::politique::{Decision, Mode};
use crate::pseudonymisation::{Ambiguite, Pseudonymiseur};
use crate::tache::Tache;
use crate::validation_sortie;
use crate::vocab::Genre;
use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

/// Appels au modèle au plus par demande (IA_COEUR §4.5).
pub const MAX_APPELS_MODELE: u8 = 2;
/// Durée maximale d'une demande ordinaire, et d'une synthèse.
pub const DUREE_MAX: Duration = Duration::from_secs(20);
pub const DUREE_MAX_SYNTHESE: Duration = Duration::from_secs(60);
/// Plafond de la réponse du modèle, en jetons, si la tâche n'en prévoit pas moins.
pub const MAX_JETONS_SORTIE: u32 = 1024;

/// Ce qu'une capacité de lecture a rendu : un texte déjà rédigé par le socle propriétaire, borné par son `volume_max`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VueCapacite {
    pub capacite: &'static str,
    pub texte: String,
    pub lignes: u32,
    /// Le socle a plafonné la vue (« et N autres ») : la réponse l'annonce.
    pub tronquee: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurCapacite {
    /// Droit, portée ou exclusion : refus du service propriétaire, sans détail.
    Refusee,
    Indisponible,
}

pub type VueFuture<'a> =
    Pin<Box<dyn Future<Output = Result<VueCapacite, ErreurCapacite>> + Send + 'a>>;

/// Exécute les lectures **pour la personne qui demande** (droits et portée recalculés par le service, jamais par le cœur).
pub trait Executeur: Send + Sync {
    fn lire<'a>(&'a self, capacite: &'static Capacite) -> VueFuture<'a>;
}

/// Réglages d'une exécution (budget de durée ; les autres budgets viennent de la tâche).
#[derive(Debug, Clone, Copy)]
pub struct Limites {
    pub duree_max: Duration,
}

impl Default for Limites {
    fn default() -> Self {
        Self {
            duree_max: DUREE_MAX,
        }
    }
}

/// Qui a produit la réponse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origine {
    /// Texte des capacités, sans modèle.
    Deterministe,
    Modele,
    /// Aucune réponse n'a pu être produite.
    Aucune,
}

/// Pourquoi la réponse est partielle ou dégradée. Codes neutres, jamais un message de fournisseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motif {
    /// Des capacités de la tâche n'ont pas été appelées : budget d'appels épuisé.
    BudgetCapacites,
    /// La durée maximale est atteinte avant la fin.
    Duree,
    /// Une capacité a été refusée ou est indisponible.
    CapaciteEnEchec(&'static str),
    /// Le modèle est indisponible : repli déterministe.
    ModeleIndisponible,
    /// Une vue a été plafonnée par son socle.
    VueTronquee(&'static str),
    /// Le contexte n'a pas pu être minimisé (classe, nom ambigu, nonce) : rien n'est envoyé au modèle.
    ContexteRefuse,
    /// La sortie du modèle a été rejetée par la validation (jeton inconnu, nombre absent des sources, vide, trop longue).
    SortieRejetee,
    /// Un texte contient une formulation d'instruction : signalé au journal, sans effet sur les droits.
    InstructionDetectee,
    /// Une capacité de la tâche est une commande : l'orchestrateur n'en exécute aucune.
    CommandeIgnoree(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortieTache {
    pub tache: &'static str,
    pub reponse: Option<String>,
    pub origine: Origine,
    /// Vrai si un motif (hors repli annoncé) a limité la réponse.
    pub partielle: bool,
    pub motifs: Vec<Motif>,
    /// Capacités effectivement appelées (journal IA).
    pub capacites_appelees: Vec<&'static str>,
    pub appels_modele: u8,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
    /// Fournisseur interrogé (code de la liste blanche), s'il y en a eu un.
    pub fournisseur: Option<&'static str>,
    /// Un nom partiel désigne plusieurs personnes : l'appelant pose la question de désambiguïsation, **sans modèle**.
    pub ambiguite: Option<Ambiguite>,
    /// Types d'identifiants masqués avant l'envoi (journal).
    pub identifiants_masques: usize,
}

/// Ce que le cœur n'invente pas : la table des personnes de la portée et le nonce (aléa fourni par l'appelant, ≥ 128 bits).
pub struct Garde<'a> {
    pub pseudo: &'a Pseudonymiseur,
    pub nonce: &'a str,
}

fn consignes(tache: &Tache) -> String {
    // Aucune donnée personnelle dans les consignes (R-CH15) ; le texte est versionné avec la tâche.
    format!(
        "Tu es l'assistant d'un établissement scolaire. Réponds en français, brièvement, uniquement à partir des éléments fournis. \
         N'invente ni nombre, ni date, ni nom. Si une information manque, dis-le. Consignes v{}.",
        tache.version_consignes
    )
}

fn texte_deterministe(vues: &[VueCapacite]) -> Option<String> {
    if vues.is_empty() {
        return None;
    }
    Some(
        vues.iter()
            .map(|v| v.texte.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// Exécute une tâche dont la **décision a déjà été prise** par la politique (droits, ouverture, coupe-circuit, mode).
/// `demande` est le texte saisi par la personne (peut être vide pour une tâche sans question).
pub async fn executer_tache(
    reglages: &Limites,
    tache: &'static Tache,
    decision: &Decision,
    demande: &str,
    garde: &Garde<'_>,
    executeur: &dyn Executeur,
    fournisseur: &dyn Fournisseur,
) -> SortieTache {
    let debut = Instant::now();
    let mut sortie = SortieTache {
        tache: tache.code,
        reponse: None,
        origine: Origine::Aucune,
        partielle: false,
        motifs: Vec::new(),
        capacites_appelees: Vec::new(),
        appels_modele: 0,
        jetons_entree: 0,
        jetons_sortie: 0,
        fournisseur: None,
        ambiguite: None,
        identifiants_masques: 0,
    };

    // 1. Lectures, dans l'ordre déclaré par la tâche, dans la limite de son budget.
    let mut vues: Vec<VueCapacite> = Vec::new();
    for (rang, id) in tache.capacites.iter().enumerate() {
        let Some(capacite) = crate::registre::capacite(id) else {
            continue;
        };
        if capacite.genre != Genre::Lecture {
            sortie.motifs.push(Motif::CommandeIgnoree(capacite.id));
            continue;
        }
        if rang >= usize::from(tache.budget_appels_capacites) {
            sortie.motifs.push(Motif::BudgetCapacites);
            sortie.partielle = true;
            break;
        }
        if debut.elapsed() >= reglages.duree_max {
            sortie.motifs.push(Motif::Duree);
            sortie.partielle = true;
            break;
        }
        sortie.capacites_appelees.push(capacite.id);
        match executeur.lire(capacite).await {
            Ok(vue) => {
                if vue.tronquee {
                    sortie.motifs.push(Motif::VueTronquee(capacite.id));
                }
                vues.push(vue);
            }
            Err(_) => {
                sortie.motifs.push(Motif::CapaciteEnEchec(capacite.id));
                sortie.partielle = true;
            }
        }
    }

    // 2. Mode sans modèle : le déterministe répond, toujours.
    let deterministe = texte_deterministe(&vues);
    if decision.mode == Mode::SansModele || !tache.avec_modele {
        sortie.origine = if deterministe.is_some() {
            Origine::Deterministe
        } else {
            Origine::Aucune
        };
        sortie.reponse = deterministe;
        return sortie;
    }

    // 3. Mode avec modèle : un seul appel ici (le second est réservé aux tâches de rédaction, CH7), pas de réessai.
    if debut.elapsed() >= reglages.duree_max {
        sortie.motifs.push(Motif::Duree);
        sortie.partielle = true;
        return replier(sortie, tache, deterministe);
    }
    if vues.is_empty() {
        // Rien à donner au modèle : il ne répond pas dans le vide.
        return replier(sortie, tache, None);
    }
    let fiche = match contexte::construire(tache, &vues, garde.pseudo, garde.nonce) {
        Ok(f) => f,
        Err(refus) => {
            if let RefusContexte::Ambigu(a) = refus {
                sortie.ambiguite = Some(a);
            }
            sortie.motifs.push(Motif::ContexteRefuse);
            return replier(sortie, tache, deterministe);
        }
    };
    sortie.identifiants_masques = fiche.masques.len();
    if !fiche.instructions_detectees.is_empty() {
        sortie.motifs.push(Motif::InstructionDetectee);
    }
    // La demande de la personne est aussi une donnée : identifiants masqués, noms en jetons, texte encadré.
    let mut sources: Vec<String> = fiche.sources.clone();
    let mut consigne = consignes(tache);
    let mut utilisateur = fiche.texte.clone();
    let mut non_fiable = fiche.contient_non_fiable;
    if !demande.trim().is_empty() {
        let (masque, trouves) = masquer(demande.trim());
        sortie.identifiants_masques += trouves.len();
        let minimise = match garde.pseudo.pseudonymiser(&masque) {
            Ok(m) => m,
            Err(a) => {
                sortie.ambiguite = Some(a);
                sortie.motifs.push(Motif::ContexteRefuse);
                return replier(sortie, tache, deterministe);
            }
        };
        if detecter_instruction(&minimise) {
            sortie.motifs.push(Motif::InstructionDetectee);
        }
        let Some(bloc) = encadrer(&minimise, garde.nonce) else {
            sortie.motifs.push(Motif::ContexteRefuse);
            return replier(sortie, tache, deterministe);
        };
        non_fiable = true;
        sources.push(minimise);
        utilisateur.push_str("\n\nDemande :\n");
        utilisateur.push_str(&bloc);
    }
    if non_fiable && nonce_valide(garde.nonce) {
        consigne.push(' ');
        consigne.push_str(&consigne_donnees(garde.nonce));
    }
    let messages = vec![
        MessageModele {
            role: RoleModele::Systeme,
            contenu: consigne,
        },
        MessageModele {
            role: RoleModele::Utilisateur,
            contenu: utilisateur,
        },
    ];
    let requete = RequeteModele {
        tache_code: tache.code,
        messages,
        max_jetons_sortie: tache.budget_jetons.min(MAX_JETONS_SORTIE),
    };
    sortie.appels_modele = 1;
    sortie.fournisseur = Some(fournisseur.code());
    match fournisseur.completer(&requete).await {
        Ok(rep) => {
            sortie.jetons_entree = rep.jetons_entree;
            sortie.jetons_sortie = rep.jetons_sortie;
            let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
            match validation_sortie::valider(&rep.texte, &sources, garde.pseudo) {
                Ok(v) => {
                    sortie.reponse = Some(garde.pseudo.restituer(&v.texte));
                    sortie.origine = Origine::Modele;
                    sortie
                }
                Err(_) => {
                    sortie.motifs.push(Motif::SortieRejetee);
                    replier(sortie, tache, deterministe)
                }
            }
        }
        _ => {
            sortie.motifs.push(Motif::ModeleIndisponible);
            replier(sortie, tache, deterministe)
        }
    }
}

/// Repli : la version déterministe si la tâche en a une, sinon aucune réponse (et l'appelant dit « indisponible »).
fn replier(mut sortie: SortieTache, tache: &Tache, deterministe: Option<String>) -> SortieTache {
    if tache.degradable && deterministe.is_some() {
        sortie.origine = Origine::Deterministe;
        sortie.reponse = deterministe;
    } else {
        sortie.origine = Origine::Aucune;
        sortie.reponse = None;
    }
    sortie
}
