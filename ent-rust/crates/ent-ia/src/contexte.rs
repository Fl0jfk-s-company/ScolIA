//! Fiche de contexte envoyée à un modèle (socle 30, lot CH4b ; R-CH4, R-CH7, R-CH15, IA-P6). Elle n'est faite **que** des vues rendues
//! par les lectures autorisées de l'appelant : jamais une ligne de table, jamais un identifiant interne. Trois traitements, dans cet
//! ordre, pour chaque vue :
//!
//! 1. **classe** : la sensibilité de la capacité doit être admise par la classe de traitement de la tâche (du C3 jamais en classe
//!    standard, du C4 jamais) ; sinon la fiche est refusée en entier (échec fermé) ;
//! 2. **identifiants** : INE, NIR, IBAN, téléphone, e-mail sont remplacés par un jeton de type ;
//! 3. **personnes** : les noms de la portée deviennent des jetons ; un nom partiel ambigu refuse la fiche.
//!
//! Le texte d'une capacité qui expose des saisies de tiers (`donnees_non_fiables`) est ensuite **encadré** (nonce) et signalé si une
//! formulation d'instruction y est détectée.

use crate::capacite::Capacite;
use crate::encadrement::{detecter_instruction, encadrer, nonce_valide};
use crate::identifiants::{masquer, Identifiant};
use crate::orchestrateur::VueCapacite;
use crate::pseudonymisation::{Ambiguite, Pseudonymiseur};
use crate::registre::capacite;
use crate::tache::Tache;
use crate::vocab::Sensibilite;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusContexte {
    /// La vue vient d'une capacité inconnue du registre.
    CapaciteInconnue(String),
    /// Sensibilité au-delà de ce que la classe de traitement de la tâche admet (ou secret C4).
    SensibiliteHorsClasse(&'static str),
    /// Un nom partiel désigne plusieurs personnes de la portée.
    Ambigu(Ambiguite),
    /// Texte non fiable sans nonce valide.
    NonceInvalide,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fiche {
    /// Le texte envoyé au modèle (une section par capacité).
    pub texte: String,
    /// Les vues **telles que données au modèle** (minimisées, pseudonymisées) : base de la validation des nombres en sortie.
    pub sources: Vec<String>,
    /// Types d'identifiants masqués (journal).
    pub masques: Vec<Identifiant>,
    /// Capacités dont le texte contient une formulation d'instruction (journal d'alerte ; sans effet sur les droits).
    pub instructions_detectees: Vec<&'static str>,
    /// Au moins un bloc encadré : la consigne « donnée, pas instruction » doit être ajoutée au message système.
    pub contient_non_fiable: bool,
}

/// Construit la fiche de contexte d'une tâche à partir des vues déjà autorisées.
pub fn construire(
    tache: &Tache,
    vues: &[VueCapacite],
    pseudo: &Pseudonymiseur,
    nonce: &str,
) -> Result<Fiche, RefusContexte> {
    construire_avec(&capacite, tache, vues, pseudo, nonce)
}

/// Comme [`construire`], avec un registre fourni (les tests y mettent des capacités sensibles que le registre du socle 30 n'a pas).
pub(crate) fn construire_avec(
    registre: &dyn Fn(&str) -> Option<&'static Capacite>,
    tache: &Tache,
    vues: &[VueCapacite],
    pseudo: &Pseudonymiseur,
    nonce: &str,
) -> Result<Fiche, RefusContexte> {
    let mut sections = Vec::new();
    let mut sources = Vec::new();
    let mut masques: Vec<Identifiant> = Vec::new();
    let mut instructions = Vec::new();
    let mut non_fiable = false;
    for vue in vues {
        let cap = registre(vue.capacite)
            .ok_or_else(|| RefusContexte::CapaciteInconnue(vue.capacite.to_string()))?;
        if cap.sensibilite >= Sensibilite::C4 || !tache.classe.admet(cap.sensibilite) {
            return Err(RefusContexte::SensibiliteHorsClasse(cap.id));
        }
        let (masque, trouves) = masquer(&vue.texte);
        masques.extend(trouves);
        let minimise = pseudo
            .pseudonymiser(&masque)
            .map_err(RefusContexte::Ambigu)?;
        sources.push(minimise.clone());
        let corps = if cap.donnees_non_fiables {
            if !nonce_valide(nonce) {
                return Err(RefusContexte::NonceInvalide);
            }
            non_fiable = true;
            if detecter_instruction(&minimise) {
                instructions.push(cap.id);
            }
            encadrer(&minimise, nonce).ok_or(RefusContexte::NonceInvalide)?
        } else {
            minimise
        };
        sections.push(format!("[{}]\n{}", cap.id, corps));
    }
    masques.sort();
    masques.dedup();
    Ok(Fiche {
        texte: sections.join("\n\n"),
        sources,
        masques,
        instructions_detectees: instructions,
        contient_non_fiable: non_fiable,
    })
}
