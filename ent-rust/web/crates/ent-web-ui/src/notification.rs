//! Notifications brèves (« toasts ») : confirmations non bloquantes.
//!
//! Règles : jamais pour une erreur bloquante (utiliser `Alerte` dans la page) ;
//! annoncées aux lecteurs d'écran (zone `role="status"`) ; fermables ; disparition
//! automatique après quelques secondes.
//!
//! Utilisation : `fournir_notifications()` une fois (racine de l'application),
//! `<ZoneNotifications/>` une fois dans la page, puis `use_notifications().succes("…")`.

use leptos::prelude::*;

use crate::bouton::{Bouton, Taille, Variante};

/// Ton d'une notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ton {
    Info,
    Succes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: u64,
    pub ton: Ton,
    pub texte: String,
}

/// Accès aux notifications (copiable, à récupérer avec [`use_notifications`]).
#[derive(Clone, Copy)]
pub struct Notifications {
    liste: RwSignal<Vec<Notification>>,
    prochain: RwSignal<u64>,
    /// Vrai pendant le survol ou le focus clavier : la disparition automatique est suspendue (RGAA 13.1).
    pause: RwSignal<bool>,
    // Utilisée seulement dans le navigateur (minuterie de disparition).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    duree_ms: u64,
}

/// Durée d'affichage par défaut.
pub const DUREE_NOTIFICATION_MS: u64 = 6_000;

impl Notifications {
    /// Crée un gestionnaire (sans le placer dans le contexte).
    pub fn new(duree_ms: u64) -> Self {
        Self {
            liste: RwSignal::new(Vec::new()),
            prochain: RwSignal::new(1),
            pause: RwSignal::new(false),
            duree_ms,
        }
    }

    pub fn succes(&self, texte: impl Into<String>) -> u64 {
        self.ajouter(Ton::Succes, texte.into())
    }

    pub fn info(&self, texte: impl Into<String>) -> u64 {
        self.ajouter(Ton::Info, texte.into())
    }

    pub fn fermer(&self, id: u64) {
        self.liste.update(|l| l.retain(|n| n.id != id));
    }

    pub fn liste(&self) -> Vec<Notification> {
        self.liste.get()
    }

    /// Programme la fermeture ; tant que la zone est survolée ou a le focus, on repousse.
    #[cfg(target_arch = "wasm32")]
    fn armer(self, id: u64) {
        set_timeout(
            move || {
                if self.pause.get_untracked() {
                    self.armer(id);
                } else {
                    self.fermer(id);
                }
            },
            std::time::Duration::from_millis(self.duree_ms),
        );
    }

    /// Suspend ou reprend la disparition automatique.
    pub fn suspendre(&self, en_pause: bool) {
        self.pause.set(en_pause);
    }

    fn ajouter(&self, ton: Ton, texte: String) -> u64 {
        let id = self.prochain.get_untracked();
        self.prochain.set(id + 1);
        self.liste
            .update(|l| l.push(Notification { id, ton, texte }));
        #[cfg(target_arch = "wasm32")]
        if self.duree_ms > 0 {
            (*self).armer(id);
        }
        id
    }
}

/// Place le gestionnaire de notifications dans le contexte et le renvoie.
pub fn fournir_notifications() -> Notifications {
    let n = Notifications::new(DUREE_NOTIFICATION_MS);
    provide_context(n);
    n
}

/// Gestionnaire de notifications du contexte.
pub fn use_notifications() -> Notifications {
    use_context::<Notifications>()
        .expect("fournir_notifications() doit être appelé à la racine de l'application")
}

/// Zone d'affichage des notifications (une seule par page).
#[component]
pub fn ZoneNotifications() -> impl IntoView {
    let n = use_notifications();
    view! {
        // `role="status"` n'est pas permis sur une liste (axe : aria-allowed-role, et ses éléments ne sont plus
        // des `listitem`) : la zone annoncée est un `div`, la liste est à l'intérieur.
        <div
            class="ui-notifications"
            role="status"
            aria-live="polite"
            aria-label="Notifications"
            on:mouseenter=move |_| n.suspendre(true)
            on:mouseleave=move |_| n.suspendre(false)
            on:focusin=move |_| n.suspendre(true)
            on:focusout=move |_| n.suspendre(false)
        >
            <ol class="ui-notifications__liste">
            <For
                each=move || n.liste()
                key=|x| x.id
                children=move |x| {
                    let classe = match x.ton {
                        Ton::Succes => "ui-notification ui-notification--succes",
                        Ton::Info => "ui-notification ui-notification--info",
                    };
                    let id = x.id;
                    view! {
                        <li class=classe>
                            <p class="ui-notification__texte">{x.texte}</p>
                            <Bouton
                                variante=Variante::Discret
                                taille=Taille::Compacte
                                libelle_accessible="Fermer la notification"
                                on_click=Callback::new(move |_| n.fermer(id))
                            >
                                <span aria-hidden="true">"×"</span>
                            </Bouton>
                        </li>
                    }
                }
            />
            </ol>
        </div>
    }
}
