//! Lien vers les sorties d'internes pour qui peut en préparer sans avoir la rubrique Internat (professeur, quand
//! l'établissement l'autorise). Le serveur décide ; rien n'est affiché sinon.

use ent_web_ui::{LienBouton, Variante};
use leptos::prelude::*;

use crate::noyau::session;

#[component]
pub fn LienSortiesInternes() -> impl IntoView {
    let p =
        LocalResource::new(
            move || async move { session::client().internat_preparation_groupe().await },
        );
    view! {
        {move || p.get().and_then(Result::ok).filter(|p| p.peut_preparer && !p.peut_regler).map(|_| view! {
            <p>
                <LienBouton href="/web/internat/groupes".to_string() variante=Variante::Secondaire>
                    "Sorties d'internes (internat)"
                </LienBouton>
            </p>
        })}
    }
}
