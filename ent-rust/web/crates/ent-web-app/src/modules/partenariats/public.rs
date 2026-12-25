//! Catalogue public des offres partenaires, hors coquille et sans session.

use ent_web_api::types_partenariats::*;
use ent_web_api::ClientAccueilPublic;
use ent_web_ui::{Alerte, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use crate::noyau::temps::date_heure_paris;

/// Établissement (`?etab=`, labo seulement), lu dans le navigateur.
fn client() -> RwSignal<Option<ClientAccueilPublic>> {
    let requete = use_query_map();
    let client = RwSignal::new(None);
    Effect::new(move |_| {
        let etab = requete
            .with(|q| q.get("etab"))
            .and_then(|e| e.trim().parse::<Uuid>().ok());
        client.set(Some(ClientAccueilPublic {
            base: String::new(),
            etab,
        }));
    });
    client
}

#[component]
pub fn PageOffresPubliques() -> impl IntoView {
    let client = client();
    let offres = LocalResource::new(move || {
        let client = client.get();
        async move {
            match client {
                Some(c) => Some(c.offres_partenaires().await),
                None => None,
            }
        }
    });
    view! {
        <Title text="Offres partenaires"/>
        <main class="page-publique pile">
            <h1>"Offres partenaires"</h1>
            {move || match offres.get().flatten() {
                None => view! { <Squelette lignes=4 libelle="Chargement des offres…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune offre pour le moment."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|o| view! {
                            <li>
                                <a href=format!("/web/offres-partenaires/{}", o.slug)>{o.titre.clone()}</a>
                                <p>{[o.categorie, o.niveaux.join(", "), o.partenaire].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ")}</p>
                                <p>{o.resume}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </main>
    }
}

#[component]
pub fn PageOffrePublique() -> impl IntoView {
    let client = client();
    let parametres = use_params_map();
    let offre = LocalResource::new(move || {
        let client = client.get();
        let slug = parametres.with(|p| p.get("slug")).unwrap_or_default();
        async move {
            match client {
                Some(c) => Some(c.offre_partenaire(&slug).await),
                None => None,
            }
        }
    });
    view! {
        <Title text="Offre partenaire"/>
        <main class="page-publique pile">
            <p><a href="/web/offres-partenaires">"Toutes les offres"</a></p>
            {move || match offre.get().flatten() {
                None => view! { <Squelette lignes=4 libelle="Chargement de l'offre…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Some(Ok(o)) => view! {
                    <h1>{o.titre.clone()}</h1>
                    <Fiche offre=o.clone()/>
                    {o.inscription_en_ligne.then(|| view! {
                        <p>"L'inscription se fait depuis votre espace famille : "<a href="/web/mes-partenariats">"mes partenariats"</a>"."</p>
                    })}
                }.into_any(),
            }}
        </main>
    }
}

/// Contenu d'une offre, commun au catalogue et à l'espace famille.
#[component]
pub(super) fn Fiche(offre: PartPubliqueDto) -> impl IntoView {
    let o = offre;
    let bloc = |titre: &'static str, texte: String| {
        (!texte.is_empty()).then(|| {
            view! {
                <p><strong>{titre}</strong></p>
                {texte.lines().map(|l| view! { <p>{l.to_string()}</p> }).collect_view()}
            }
        })
    };
    view! {
        {(!o.partenaire.is_empty()).then(|| view! { <p>{format!("Proposé par {}", o.partenaire)}</p> })}
        {o.description.lines().map(|l| view! { <p>{l.to_string()}</p> }).collect_view()}
        {bloc("Tarif", o.tarif.clone())}
        {bloc("Contact", o.contact.clone())}
        {o.places_restantes.map(|p| view! { <p>{format!("Places restantes : {p}")}</p> })}
        {o.cloture_le.map(|c| view! { <p>{format!("Inscriptions jusqu'au {}.", date_heure_paris(c))}</p> })}
        {(!o.dates.is_empty()).then(|| view! {
            <p><strong>"Dates"</strong></p>
            <ul>
                {o.dates.iter().filter(|d| !d.annule).map(|d| view! {
                    <li>{format!(
                        "{} : {} {} {}",
                        if d.nature == "reunion" { "Réunion d'information" } else { "Créneau" },
                        date_heure_paris(d.debut),
                        d.titre,
                        d.lieu,
                    )}</li>
                }).collect_view()}
            </ul>
        })}
    }
}
