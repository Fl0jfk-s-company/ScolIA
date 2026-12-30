//! Règles de la visio, à lire une fois par année scolaire (socle 33, VIS-160). Tant qu'elles ne sont pas lues, un
//! rappel reste en tête de la page ; rien n'empêche de rejoindre une salle.

use ent_web_ui::{Alerte, Bouton, Niveau};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Les règles communes à tous les établissements.
pub const REGLES: [&str; 6] = [
    "Entrez avec votre vrai nom, depuis un endroit calme.",
    "Coupez votre micro quand vous ne parlez pas.",
    "N'enregistrez rien, ne photographiez pas l'écran, ne filmez pas les autres.",
    "Ne transmettez ni le lien ni le code d'une salle.",
    "Restez respectueux dans la conversation écrite : elle peut être conservée.",
    "Signalez un comportement gênant avec le bouton « Signaler ».",
];

#[component]
pub fn CharteVisio() -> impl IntoView {
    let lue = LocalResource::new(|| async { session::client().visio_charte_lue().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lue.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || matches!(lue.get(), Some(Ok(false))).then(|| view! {
            <section class="visio-charte">
                <Alerte niveau=Niveau::Info titre="Avant votre première visio de l'année, lisez les règles.".to_string()/>
                <ul>{REGLES.iter().map(|r| view! { <li>{*r}</li> }).collect_view()}</ul>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().visio_accuser_charte().await?;
                    Ok("Merci, c'est noté.".to_string())
                }))>"J'ai lu les règles"</Bouton>
            </section>
        })}
    }
}
