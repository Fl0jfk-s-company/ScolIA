//! Messagerie entre collègues (`/web/collegues`) : conversations à deux et salons du personnel, réglages et
//! activation des notifications de ce navigateur. Droits décidés par le serveur ; une famille ou un élève reçoit un
//! refus. La conversation ouverte se relit toutes les dix secondes.

mod conversation;
mod liste;

pub use conversation::PageConversationCollegue;
pub use liste::PageCollegues;

use leptos::prelude::*;

/// Relit périodiquement tant que la page est réellement visible (navigateur uniquement). Un onglet resté ouvert en
/// arrière-plan ne relit rien : relire marque la conversation lue, ce qui couperait les notifications et l'e-mail.
pub(crate) fn relire_toutes_les(secondes: u64, relire: Callback<()>) {
    #[cfg(target_arch = "wasm32")]
    if let Ok(h) = set_interval_with_handle(
        move || {
            let cache = web_sys::window()
                .and_then(|w| w.document())
                .is_some_and(|d| d.hidden());
            if !cache {
                relire.run(());
            }
        },
        std::time::Duration::from_secs(secondes),
    ) {
        on_cleanup(move || h.clear());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (secondes, relire);
}

/// Bouton d'activation des notifications de ce navigateur : le script `/web/push.js` le prend en charge (l'abonnement
/// passe par les interfaces du navigateur). Sans configuration du serveur, il l'annonce et ne fait rien.
#[component]
pub(crate) fn ActiverNotifications() -> impl IntoView {
    view! {
        <div>
            <button type="button" class="ui-btn ui-btn--secondaire" data-push-activer="">
                "Me prévenir sur ce navigateur"
            </button>
            <p data-push-etat="" role="status"></p>
        </div>
    }
}
