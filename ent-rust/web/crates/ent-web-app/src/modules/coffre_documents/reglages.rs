//! Réglage du libre-service (socle 7, lot D12) : quelles attestations les familles obtiennent seules. Droit
//! `documents.modeles.parametrer`, vérifié par le serveur.

use ent_types::documents_signature::{NatureLibreServiceDto, ReglageLibreServiceDto};
use ent_web_ui::{Bouton, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn ReglagesLibreService() -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().libre_service_reglages().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section aria-labelledby="cf-libre">
            <h2 id="cf-libre" class="vs-section-titre">"Attestations en libre-service"</h2>
            <p class="texte-attenue">"Les familles obtiennent seules les attestations ouvertes ici, sans passer par le secrétariat."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du réglage…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|n| view! { <LigneNature nature=n ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneNature(nature: NatureLibreServiceDto, ecriture: Ecriture) -> impl IntoView {
    let ouvert = nature.ouvert;
    let code = nature.nature_code.clone();
    let libelle = nature.libelle.clone();
    let geste = if ouvert { "Fermer" } else { "Ouvrir" };
    let accessible = format!("{geste} aux familles : {libelle}");
    view! {
        <li class="ui-liste__element documents__demande">
            <span class="ui-liste__principal">{libelle}</span>
            <span class="texte-attenue">{if ouvert { "Ouverte aux familles" } else { "Fermée" }}</span>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=accessible
                on_click=Callback::new(move |_| {
                    let r = ReglageLibreServiceDto { nature_code: code.clone(), actif: !ouvert };
                    ecriture.lancer(async move {
                        session::client().libre_service_regler(&r).await?;
                        Ok("Réglage enregistré.".to_string())
                    });
                })>{geste}</Bouton>
        </li>
    }
}
