//! Flux « quelque chose a changé » en SSE (M12, `GET /messages/flux/sse`, par le relais à cookie). Aucun contenu ne passe :
//! l'événement déclenche la relecture par les routes ordinaires.

use leptos::prelude::*;

/// Le flux ouvert, s'il y en a un.
#[derive(Clone, Copy)]
pub(crate) struct FluxSse {
    #[cfg(target_arch = "wasm32")]
    source: Option<StoredValue<Ouvert, LocalStorage>>,
}

#[cfg(target_arch = "wasm32")]
struct Ouvert {
    source: web_sys::EventSource,
    _rappel: leptos::wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
}

impl FluxSse {
    /// Vrai tant que le navigateur tient (ou rétablit) la connexion.
    pub(crate) fn actif(self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            return self
                .source
                .and_then(|s| {
                    s.try_with_value(|o| o.source.ready_state() != web_sys::EventSource::CLOSED)
                })
                .unwrap_or(false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        false
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn ouvrir(relire: Callback<()>) -> FluxSse {
    use leptos::wasm_bindgen::closure::Closure;
    use leptos::wasm_bindgen::JsCast;

    let adresse = format!("{}/messages/flux/sse", ent_web_api::PREFIXE_RELAIS);
    let Ok(source) = web_sys::EventSource::new(&adresse) else {
        return FluxSse { source: None };
    };
    // Le premier événement ne donne que le curseur : rien à relire.
    let mut premier = true;
    let rappel = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_| {
        if !std::mem::take(&mut premier) {
            relire.run(());
        }
    });
    if source
        .add_event_listener_with_callback("flux", rappel.as_ref().unchecked_ref())
        .is_err()
    {
        source.close();
        return FluxSse { source: None };
    }
    let ouvert = StoredValue::new_local(Ouvert {
        source,
        _rappel: rappel,
    });
    on_cleanup(move || {
        ouvert.try_with_value(|o| o.source.close());
    });
    FluxSse {
        source: Some(ouvert),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn ouvrir(_relire: Callback<()>) -> FluxSse {
    FluxSse {}
}
