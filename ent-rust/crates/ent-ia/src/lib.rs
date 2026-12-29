//! Cœur IA de ScolIA (socle 30, lot CH1) : le **contrat** que chaque socle remplit pour que l'assistant puisse lire ou préparer quelque chose.
//!
//! Ce crate ne fait que décrire et refuser :
//! - [`vocab`] : vocabulaire fermé (genre, sensibilité C0–C4, niveaux de confirmation N1–N3, portées, profils, classes de traitement) ;
//! - [`capacite`] : une capacité nommée, ses droits D-017, sa sensibilité, son volume ; ses règles de validité ;
//! - [`registre`] : le registre **statique et compilé** des capacités (aucun établissement, aucune donnée, aucun modèle n'y ajoute rien) ;
//! - [`tache`] : les tâches typées (liste fixe), les capacités qu'elles peuvent appeler, leur classe de traitement ;
//! - [`contexte`], [`pseudonymisation`], [`identifiants`], [`encadrement`], [`validation_sortie`] (lot CH4b) : minimisation du contexte envoyé
//!   à un modèle, jetons de personnes, masquage des identifiants, texte non fiable encadré, validation de la sortie ;
//! - [`fournisseur`] et [`orchestrateur`] (lot CH4a) : le contrat d'un modèle (nul, simulé), l'enchaînement lectures puis modèle, le budget ;
//! - [`politique`] : la décision « cette personne peut-elle lancer cette tâche, avec ou sans modèle ? » (coupe-circuit, droits, ouverture,
//!   sensibilité, plafond), sans base de données.
//!
//! Garde de conception (IA_COEUR §5.4) : aucune capacité sans droit, aucune commande sans simulation ni confirmation, rien de C4 jamais
//! ouvert, du C3 seulement sous `ia.donnees_sensibles`, une commande fermée à l'IA n'est jamais appelée par une tâche. Aucun réseau ici.

pub mod capacite;
pub mod comprehension;
pub mod contexte;
pub mod encadrement;
pub mod envoi;
pub mod evals;
mod evals_metiers;
pub mod extraction;
pub mod fournisseur;
pub mod identifiants;
pub mod lecture_texte;
pub mod metiers;
pub mod orchestrateur;
pub mod plan;
pub mod politique;
pub mod pseudonymisation;
pub mod registre;
pub mod sante_langues;
pub mod tache;
pub mod validation_sortie;
pub mod vocab;

pub use capacite::{valider, Capacite, Violation};
pub use envoi::{envoyer, parle_de_sante, DemandeEnvoi, Personne, RefusEnvoi, SortieEnvoi};
pub use fournisseur::{
    Fournisseur, FournisseurNul, FournisseurSimule, MessageModele, ReponseModele, RequeteModele,
    RoleModele,
};
pub use metiers::{metier, CibleMetier, Metier, METIERS};
pub use orchestrateur::{executer_tache, Executeur, Garde, Origine, SortieTache, VueCapacite};
pub use politique::{decider, Acteur, Decision, Etat, Mode, Ouverture, Refus, Reglage};
pub use pseudonymisation::{Categorie, Pseudonymiseur, PERSONNE_INCONNUE};
pub use registre::{capacite, REGISTRE};
pub use sante_langues::{parle_de_sante_toutes_langues, LANGUES_AVEC_LEXIQUE};
pub use tache::{
    tache, toutes as toutes_les_taches, valider_taches, Tache, ViolationTache, TACHES,
    TACHES_A_VENIR, TACHES_PORTEE_FILTREE,
};
pub use vocab::{
    fournisseur_autorise, ClasseTraitement, Genre, NiveauConfirmation, PorteeCible, Profil,
    Reversibilite, Sensibilite, FOURNISSEURS_AUTORISES,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_comprehension;
#[cfg(test)]
mod tests_contexte;
#[cfg(test)]
mod tests_orchestrateur;
