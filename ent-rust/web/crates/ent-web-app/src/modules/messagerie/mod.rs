//! Messagerie : boîte de réception, conversation, nouveau message — pour tous les rôles
//! autorisés (personnel de la messagerie, famille, élève). Routes existantes d'`ent-api`
//! (`/messages/fils*`, `/messages/modeles`, `/messages/{id}/pieces`, `/messages/pieces/{id}`,
//! `/famille/enfants`, `/eleves/search`) ; droits, cloisonnement par établissement et accusés
//! de lecture sont décidés par le serveur, l'interface ne fait que s'y adapter.

mod actions_protection;
mod boite;
mod boite_reglages;
mod boites_service;
mod brouillons;
mod complements;
mod export;
pub(crate) mod fichiers;
mod fil;
mod flux_sse;
mod gestes;
mod groupe;
pub mod modele;
mod modele_boites;
mod moderation;
mod moderation_modele;
mod mot_classe;
mod mots;
mod nouveau;
mod outils;
mod plus_tard;
mod protection;
mod signalements;
mod suivi_fil;
mod supervision;
mod traduction;

pub use boite::PageMessages;
pub use boites_service::PageBoitesService;
pub use brouillons::PageBrouillons;
pub use complements::PageMeConfier;
pub use fil::PageConversation;
pub use groupe::PageEnvoiGroupe;
pub use moderation::PageModeration;
pub use mot_classe::PageMotDeClasse;
pub use mots::PageMotsASigner;
pub use nouveau::PageNouveauMessage;
pub use outils::{PageMessageTelephonique, PageOutilsMessages};
pub use protection::PageProtection;
pub use signalements::PageSignalements;
pub use supervision::PageSupervision;

use ent_web_api::ApiError;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::modules::collegues::relire_toutes_les;
use crate::noyau::reconnexion;
use crate::noyau::session;

/// Adresse du formulaire de nouveau message.
pub const NOUVEAU: &str = "/web/messages/nouveau";

/// M12 : tant que la page est visible, demande toutes les dix secondes au serveur s'il y a du nouveau et ne relit
/// (`relire`) que dans ce cas. Un échec (réseau, limite) se rattrape au tour suivant, sans rien afficher.
pub(crate) fn suivre_le_flux(relire: Callback<()>) {
    let curseur = RwSignal::new(None::<String>);
    // Le flux SSE d'abord ; l'interrogation ne sert que s'il est fermé (navigateur, limite, réseau coupé).
    let sse = flux_sse::ouvrir(relire);
    relire_toutes_les(
        10,
        Callback::new(move |_: ()| {
            if sse.actif() {
                return;
            }
            spawn_local(async move {
                let apres = curseur.try_get_untracked().flatten();
                if let Ok(f) = session::client().flux_messagerie(apres.as_deref()).await {
                    let nouveau = apres.is_some() && (f.resynchro || !f.fils.is_empty());
                    if curseur.try_set(Some(f.curseur)).is_none() && nouveau {
                        // L'écran a pu être quitté pendant la demande.
                        relire.try_run(());
                    }
                }
            });
        }),
    );
}

/// Suite commune à un échec d'écriture : renvoie le message à afficher ; sur 401 la fenêtre
/// de reconnexion s'ouvre par-dessus la page (le message et la saisie restent).
pub(crate) fn traiter_echec(erreur: &ApiError) -> String {
    if matches!(erreur, ApiError::NonConnecte) {
        reconnexion::signaler_session_perdue();
        return reconnexion::MESSAGE_SESSION_EXPIREE.into();
    }
    erreur.message_utilisateur()
}

/// Donne le focus à l'élément `id` (navigateur uniquement), après le prochain dessin.
#[cfg(target_arch = "wasm32")]
pub(crate) fn focaliser(id: &'static str) {
    use leptos::wasm_bindgen::JsCast;
    leptos::prelude::set_timeout(
        move || {
            if let Some(el) = leptos::prelude::document()
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        },
        std::time::Duration::from_millis(60),
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn focaliser(_id: &'static str) {}

/// Donne le focus à l'élément `id` seulement si rien dans la page n'a le focus (arrivée sur
/// une page après une action : le formulaire précédent a disparu). Navigateur uniquement.
#[cfg(target_arch = "wasm32")]
pub(crate) fn focaliser_si_perdu(id: &'static str) {
    use leptos::wasm_bindgen::JsCast;
    leptos::prelude::set_timeout(
        move || {
            let doc = leptos::prelude::document();
            let perdu = doc
                .active_element()
                .is_none_or(|a| a.tag_name().eq_ignore_ascii_case("body"));
            if perdu {
                if let Some(el) = doc
                    .get_element_by_id(id)
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            }
        },
        std::time::Duration::from_millis(250),
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn focaliser_si_perdu(_id: &'static str) {}
