//! Partenariats et offres.
//!
//! - public : `/web/offres-partenaires` et `/web/offres-partenaires/{nom}` (`public.rs`) ;
//! - famille : `/web/mes-partenariats` (`famille.rs`) ;
//! - équipe : `/web/partenariats` (`equipe.rs`).
//!
//! Places, dates, niveaux visés et droits sont décidés par le serveur ; l'écran transporte et affiche.

mod convention;
mod equipe;
mod famille;
pub mod modele;
mod public;
mod suivi;

pub use equipe::PageEquipePartenariats;
pub use famille::PageMesPartenariats;
pub use public::{PageOffrePublique, PageOffresPubliques};
pub use suivi::PageSuiviPartenaire;

use ent_web_api::ApiError;
use ent_web_ui::Notifications;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::noyau::reconnexion;

/// Exécute un geste : message de retour, puis rechargement s'il a réussi.
fn geste<F>(notifications: Notifications, recharger: Callback<()>, message: &'static str, f: F)
where
    F: std::future::Future<Output = Result<(), ApiError>> + 'static,
{
    spawn_local(async move {
        match f.await {
            Ok(()) => {
                notifications.succes(message);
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
