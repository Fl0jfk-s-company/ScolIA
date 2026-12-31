//! « Présences » : le calendrier des absences d'une semaine (ABP-173) et la réponse présent / absent / inconnu
//! pour une personne (ABP-155). Aucune nature ni motif : le serveur n'en envoie pas.

use chrono::Duration;
use ent_web_ui::{Bouton, EtatVide, LienBouton, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardePersonnel;
use super::modele_presences::{absents_du, libelle_presence, lundi_de};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PagePresences() -> impl IntoView {
    view! {
        <Title text="Présences"/>
        <GardePersonnel titre="Présences" sous_titre="Qui est là, qui est absent, sans jamais le motif.">
            <Semaine/>
            <UnePersonne/>
        </GardePersonnel>
    }
}

#[component]
fn Semaine() -> impl IntoView {
    let lundi = RwSignal::new(lundi_de(aujourdhui()));
    let liste = LocalResource::new(move || {
        let du = lundi.get();
        async move {
            session::client()
                .absp_organisation(du, du + Duration::days(6))
                .await
        }
    });
    view! {
        <section class="absp-section" aria-labelledby="absp-calendrier">
            <h2 id="absp-calendrier" class="vs-section-titre">"Calendrier des absences"</h2>
            <p class="absp-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lundi.update(|d| *d -= Duration::days(7)))>"Semaine précédente"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lundi.set(lundi_de(aujourdhui())))>"Cette semaine"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lundi.update(|d| *d += Duration::days(7)))>"Semaine suivante"</Bouton>
            </p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du calendrier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let depart = lundi.get_untracked();
                    view! {
                        <ul class="ui-liste">
                            {(0..7).map(|i| {
                                let jour = depart + Duration::days(i);
                                let noms = absents_du(&l, jour);
                                // Le week-end n'apparaît que s'il porte une absence.
                                (i < 5 || !noms.is_empty()).then(|| view! {
                                    <li class="ui-liste__element">
                                        <strong>{date_longue(jour)}</strong>
                                        " : "
                                        {if noms.is_empty() { "personne d'absent".to_string() } else { noms.join(", ") }}
                                    </li>
                                })
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <p class="absp-barre"><LienBouton href="/web/personnel/ce-matin" variante=Variante::Secondaire>"Ce matin"</LienBouton></p>
        </section>
    }
}

#[component]
fn UnePersonne() -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let annuaire = LocalResource::new(|| async { session::client().absp_annuaire().await });
    let presence = LocalResource::new(move || {
        let choisi = Uuid::parse_str(&agent.get()).ok();
        async move {
            match choisi {
                Some(a) => session::client().absp_presence(a).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="absp-section" aria-labelledby="absp-presence">
            <h2 id="absp-presence" class="vs-section-titre">"Cette personne est-elle là ?"</h2>
            {move || match annuaire.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement de l'annuaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Annuaire vide" message="Aucun personnel actif."/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(l.into_iter().map(|a| (a.agent_id.to_string(), a.nom_affiche)));
                    view! { <Selection id="absp-presence-agent" libelle="Personne" valeur=agent options=options/> }.into_any()
                }
            }}
            {move || match presence.get() {
                Some(Ok(Some(p))) => view! { <p class="absp-etape" role="status">{libelle_presence(&p.statut)}</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presence.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
