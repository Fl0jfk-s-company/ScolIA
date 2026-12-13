//! Le registre **statique** des capacités (IA_COEUR §4.3). Compilé, relu en revue : aucune donnée, aucun établissement, aucun modèle n'y
//! ajoute une capacité. Chaque socle y déclare les siennes dans son propre lot (contrat §5) ; le socle 30 ne déclare que celles de
//! l'assistant lui-même (état, journal agrégé, coupe-circuit) et n'en ajoute **aucune** sur les données d'un autre socle.

use crate::capacite::Capacite;
use crate::vocab::{Genre, NiveauConfirmation, PorteeCible, Reversibilite, Sensibilite};
use ent_auth::Action;

pub const REGISTRE: &[Capacite] = &[
    Capacite {
        id: "assistant.etat.lire",
        genre: Genre::Lecture,
        socle: 30,
        droits: &[Action::IaUtiliser],
        portee: PorteeCible::Etablissement,
        sensibilite: Sensibilite::C0,
        donnees_non_fiables: false,
        volume_max: 1,
        confirmation: None,
        reversibilite: None,
        simulation: false,
        ouverte_ia: true,
        description_modele: "État de l'assistant dans l'établissement : actif ou coupé, et tâches ouvertes pour le profil de la personne.",
    },
    Capacite {
        id: "assistant.journal.resumer",
        genre: Genre::Lecture,
        socle: 30,
        droits: &[Action::IaUtiliser, Action::IaJournalLire],
        portee: PorteeCible::Etablissement,
        sensibilite: Sensibilite::C0,
        donnees_non_fiables: false,
        volume_max: 100,
        confirmation: None,
        reversibilite: None,
        simulation: false,
        ouverte_ia: true,
        description_modele: "Compteurs agrégés du journal de l'IA sur une période : demandes par tâche, avec ou sans modèle, refus. Sans contenu ni nom.",
    },
    // AST-221 : le coupe-circuit. Réservé à l'écran : l'assistant ne se désactive pas lui-même et ne prépare jamais cette commande.
    Capacite {
        id: "assistant.desactiver",
        genre: Genre::Commande,
        socle: 30,
        droits: &[Action::IaParametrer],
        portee: PorteeCible::Etablissement,
        sensibilite: Sensibilite::C0,
        donnees_non_fiables: false,
        volume_max: 1,
        confirmation: Some(NiveauConfirmation::N2),
        reversibilite: Some(Reversibilite::Annulable),
        simulation: true,
        ouverte_ia: false,
        description_modele: "Désactiver l'assistant de l'établissement immédiatement ; rien n'est effacé.",
    },
    // CH7a : l'assistant rédige un message, la personne le relit, puis **la personne** confirme l'envoi (N3, irréversible). Le texte est un
    // brouillon du socle 16 ; l'assistant n'envoie rien lui-même. Les mêmes règles que l'écran s'appliquent à l'envoi (plage calme, matrice).
    Capacite {
        id: "message.envoyer_brouillon",
        genre: Genre::Commande,
        socle: 16,
        droits: &[Action::IaUtiliser],
        portee: PorteeCible::Etablissement,
        sensibilite: Sensibilite::C0,
        donnees_non_fiables: false,
        volume_max: 1,
        confirmation: Some(NiveauConfirmation::N3),
        reversibilite: Some(Reversibilite::Irreversible),
        simulation: true,
        ouverte_ia: true,
        description_modele: "Envoyer un message rédigé par la personne avec l'assistant, après son aperçu et sa confirmation. Un message envoyé ne se reprend pas.",
    },
];

/// Cherche une capacité par son identifiant.
pub fn capacite(id: &str) -> Option<&'static Capacite> {
    REGISTRE.iter().find(|c| c.id == id)
}
