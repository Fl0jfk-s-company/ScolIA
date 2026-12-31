//! Décisions exécutoires de l'organisme de gestion (tarifs, budget), à portée de main de la facturation et de la comptabilité
//! (IVD-235). Sans décision ou sans droit, rien ne s'affiche.

use leptos::prelude::*;

use crate::noyau::session;

#[component]
pub fn DecisionsOrganisme() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().deliberations_organisme().await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => Some(view! {
                <details>
                    <summary>"Décisions exécutoires de l'organisme de gestion"</summary>
                    <ul>
                        {l.into_iter().map(|d| view! {
                            <li>{format!("Délibération {} ({}) : {}", d.reference, d.instance_libelle, d.intitule)}</li>
                        }).collect_view()}
                    </ul>
                </details>
            }),
            _ => None,
        }}
    }
}
