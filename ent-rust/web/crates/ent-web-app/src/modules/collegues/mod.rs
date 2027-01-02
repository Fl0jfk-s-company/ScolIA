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
    {
        // La poignée reste aussi dans l'intervalle : il s'arrête de lui-même si l'écran a disparu sans l'avoir
        // arrêté (page chargée directement puis quittée : la lecture d'un écran fermé faisait planter l'application).
        let poignee = std::rc::Rc::new(std::cell::Cell::new(None::<IntervalHandle>));
        let interne = poignee.clone();
        if let Ok(h) = set_interval_with_handle(
            move || {
                let cache = web_sys::window()
                    .and_then(|w| w.document())
                    .is_some_and(|d| d.hidden());
                if !tour(relire, cache) {
                    if let Some(h) = interne.take() {
                        h.clear();
                    }
                }
            },
            std::time::Duration::from_secs(secondes),
        ) {
            poignee.set(Some(h));
            on_cleanup(move || h.clear());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (secondes, relire);
}

/// Un tour de la relecture périodique, sautée quand l'onglet est caché. Rend `false` quand l'écran n'existe plus.
#[cfg(any(target_arch = "wasm32", test))]
fn tour(relire: Callback<()>, page_cachee: bool) -> bool {
    page_cachee || relire.try_run(()).is_some()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_relecture_d_un_ecran_ferme_s_arrete_sans_planter() {
        let ecran = Owner::new();
        let relire = ecran.with(|| Callback::new(|_: ()| {}));
        assert!(tour(relire, false));
        drop(ecran);
        assert!(!tour(relire, false));
    }
}
