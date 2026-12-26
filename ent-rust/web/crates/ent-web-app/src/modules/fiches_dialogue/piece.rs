//! Le choix d'un PDF signé, encodé pour le serveur.

use base64::Engine as _;
use leptos::html::Input;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::modules::cahier::fichiers::{lire_fichier_choisi, Lecture};

#[component]
pub(super) fn ChampPdf(
    id: String,
    libelle: &'static str,
    piece: RwSignal<Option<String>>,
) -> impl IntoView {
    let champ = NodeRef::<Input>::new();
    let erreur = RwSignal::new(None::<String>);
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => piece.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    piece.set(Some(
                        base64::engine::general_purpose::STANDARD.encode(f.octets),
                    ));
                }
                Lecture::Refuse(m) => {
                    piece.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=id.clone()>{libelle}</label>
            <input id=id class="ui-champ__controle" type="file" accept="application/pdf" node_ref=champ on:change=choisir/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
        </div>
    }
}
