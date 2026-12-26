//! Invitations à un événement.
//!
//! - public : `/web/evenement/{nom}` (`public.rs`), réponse sans compte ;
//! - équipe : `/web/invitations-evenements` (`equipe.rs`).
//!
//! Droits, places et identification sont décidés par le serveur ; l'écran transporte et affiche.

mod equipe;
pub mod modele;
mod public;

pub use equipe::PageEquipeInvitations;
pub use public::PageInvitationPublique;
