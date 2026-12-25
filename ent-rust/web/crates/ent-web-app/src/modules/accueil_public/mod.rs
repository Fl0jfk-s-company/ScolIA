//! Rendez-vous d'inscription et portes ouvertes.
//!
//! - publics : `/web/rendez-vous-inscription` et `/web/portes-ouvertes` (`public.rs`) ;
//! - équipe : `/web/inscriptions/rendez-vous` et `/web/portes-ouvertes-equipe` (`rdv.rs`, `portes.rs`).
//!
//! Droits, places, délais et envois sont décidés par le serveur ; l'écran transporte et affiche.

pub mod modele;
mod portes;
mod public;
mod rdv;

pub use portes::PageEquipePortesOuvertes;
pub use public::{PagePortesOuvertes, PageRendezVousInscription};
pub use rdv::PageEquipeRendezVous;

use ent_web_api::types_accueil_public::AccuseDto;
use ent_web_api::ApiError;
use ent_web_ui::Notifications;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::noyau::reconnexion;

/// Exécute un geste de l'équipe : message de retour, puis rechargement s'il a réussi.
fn geste<F>(notifications: Notifications, recharger: Callback<()>, f: F)
where
    F: std::future::Future<Output = Result<AccuseDto, ApiError>> + 'static,
{
    spawn_local(async move {
        match f.await {
            Ok(a) => {
                notifications.succes(a.message);
                recharger.run(());
            }
            Err(ApiError::NonConnecte) => {
                reconnexion::signaler_session_perdue();
                notifications.info(reconnexion::MESSAGE_SESSION_EXPIREE);
            }
            Err(e) => {
                notifications.info(e.message_utilisateur());
            }
        }
    })
}
