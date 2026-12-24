//! Prise de connaissance des règles d'usage de l'assistant (AST-226). Affichée **hors** des listes et formulaires : tant qu'elle
//! manque, le serveur refuse ceux-ci, et le bouton doit rester atteignable.

use ent_web_ui::{Bouton, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn CarteFormation(
    /// Rappelé une fois la prise de connaissance enregistrée.
    on_suivie: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(on_suivie);
    let suivie = move |_| {
        ecriture.lancer(async move {
            session::client()
                .ia_formation_suivie()
                .await
                .map(|_| "Formation enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-formation">
            <h2 id="ia-formation">"Avant d'utiliser l'assistant"</h2>
            <p>"L'assistant peut se tromper : relisez toujours ses propositions, ne lui confiez aucune donnée de santé ni aucun nom d'élève, et gardez la décision. Votre établissement exige que vous ayez pris connaissance de ces règles."</p>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(suivie)>"J'ai pris connaissance de ces règles"</Bouton>
        </section>
    }
}
