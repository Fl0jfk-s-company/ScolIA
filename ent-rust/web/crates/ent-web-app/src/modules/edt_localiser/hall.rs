//! Écran du hall : réglage (direction, secrétariat) et page publique sans compte.

use std::time::Duration;

use ent_web_ui::{Bouton, ChampTexte, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;

use super::bouton_revoquer;
use super::modele::ligne_hall;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub(super) fn ReglageHall() -> impl IntoView {
    let tour = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        tour.track();
        async { session::client().affichages_hall().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tour.update(|t| *t += 1)));
    let libelle = RwSignal::new(String::new());
    let lien = RwSignal::new(None::<String>);
    view! {
        {move || match liste.get() {
            Some(Ok(l)) => view! {
                <section class="classe-section" aria-labelledby="loc-hall">
                    <h2 id="loc-hall">"Écran du hall"</h2>
                    <p class="texte-attenue">"Les changements du jour, sans nom de professeur ni motif. Ouvrez le lien sur l'écran."</p>
                    <ChampTexte id="hall-libelle" libelle="Nom de l'écran (par exemple « Hall principal »)" valeur=libelle/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let nom = libelle.get_untracked();
                        ecriture.lancer(async move {
                            let cree = session::client().creer_affichage_hall(&nom).await?;
                            lien.set(Some(format!("/web/affichage-hall?jeton={}", cree.jeton)));
                            libelle.set(String::new());
                            Ok("Écran créé. Le lien n'est montré qu'une fois.".to_string())
                        });
                    })>"Créer un écran"</Bouton>
                    <RetourEcriture ecriture=ecriture/>
                    {move || lien.get().map(|l| view! { <p><a href=l.clone()>"Ouvrir l'écran"</a>" : "<code>{l.clone()}</code></p> })}
                    <ul class="ui-liste">
                        {l.into_iter().filter(|a| a.revoque_le.is_none()).map(|a| view! {
                            <li class="ui-liste__element">
                                <span>{a.libelle.clone()}</span>
                                {bouton_revoquer(Ecriture::nouveau(Callback::new(move |_| tour.update(|t| *t += 1))), a.id, a.libelle.clone())}
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Page publique de l'écran : relue toutes les minutes.
#[component]
pub fn PageEcranHall() -> impl IntoView {
    let requete = use_query_map();
    let tour = RwSignal::new(0u32);
    let ecran = LocalResource::new(move || {
        tour.track();
        let jeton = requete.with(|q| q.get("jeton").unwrap_or_default());
        async move { session::client().ecran_hall(&jeton).await }
    });
    Effect::new(move |_| {
        if let Ok(h) =
            set_interval_with_handle(move || tour.update(|t| *t += 1), Duration::from_secs(60))
        {
            on_cleanup(move || h.clear());
        }
    });
    view! {
        <Title text="Changements du jour"/>
        <main class="classe-section">
            <h1>"Changements du jour"</h1>
            {move || match ecran.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement…"/> }.into_any(),
                Some(Err(_)) => view! { <EtatVide titre="Écran non disponible" message="Ce lien n'est plus valable ou le serveur ne répond pas."/> }.into_any(),
                Some(Ok(e)) if e.lignes.is_empty() => view! { <EtatVide titre="Aucun changement" message="Tous les cours sont comme prévu."/> }.into_any(),
                Some(Ok(e)) => view! {
                    <p>{e.jour.format("%d/%m/%Y").to_string()}</p>
                    <ul class="ui-liste">
                        {e.lignes.iter().map(|l| view! { <li class="ui-liste__element">{ligne_hall(l)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </main>
    }
}
