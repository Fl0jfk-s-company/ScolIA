//! Compléments du socle 17 : informations du jour et images de l'enfant (familles, élèves), budget d'attention et
//! personnels sans compte (direction). Le serveur juge les droits : une section refusée reste absente sans bruit.

use ent_web_api::adresse_image_publication;
use leptos::prelude::*;

use crate::noyau::session;

#[component]
pub fn InfosDuJour() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let mut blocs = Vec::new();
        match client.enfants_famille().await {
            Ok(enfants) if !enfants.is_empty() => {
                for e in enfants {
                    if let Ok(i) = client.informations_du_jour(Some(e.id)).await {
                        blocs.push((Some(e.prenom), i));
                    }
                }
            }
            _ => {
                if let Ok(i) = client.informations_du_jour(None).await {
                    blocs.push((None, i));
                }
            }
        }
        blocs
    });
    view! {
        {move || donnees.get().map(|blocs| {
            blocs
                .into_iter()
                .filter(|(_, i)| !i.menus.is_empty() || !i.cours_annules.is_empty())
                .map(|(prenom, i)| {
                    let titre = match prenom {
                        Some(p) => format!("Aujourd'hui pour {p}"),
                        None => "Aujourd'hui".to_string(),
                    };
                    view! {
                        <section class="ra-section">
                            <h2 class="vs-section-titre">{titre}</h2>
                            <ul>{i.cours_annules.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}</ul>
                            {(!i.menus.is_empty()).then(|| view! { <p>{format!("Au menu : {}", i.menus.join(" · "))}</p> })}
                        </section>
                    }
                })
                .collect_view()
        })}
    }
}

#[component]
pub fn Apparitions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apparitions_images().await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <details class="ra-section">
                    <summary>{format!("Images où votre enfant apparaît ({})", l.len())}</summary>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|a| view! {
                            <li class="jvs-ligne">
                                <p>
                                    {format!("{} · {}", a.prenom.clone().unwrap_or_default(), a.titre)}
                                </p>
                                <img
                                    src=adresse_image_publication(a.publication_id, a.image_id)
                                    alt=a.texte_alternatif.clone()
                                    class="image-vignette"
                                />
                            </li>
                        }).collect_view()}
                    </ul>
                    <p><a href="/web/autorisations">"Gérer les accords de droit à l'image"</a></p>
                </details>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn TableauBudget() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session::client().tableau_budget_publications().await });
    view! {
        {move || match donnees.get() {
            Some(Ok(t)) => view! {
                <details class="ra-section">
                    <summary>"Budget d'attention : qui envoie combien d'avis"</summary>
                    <h3>"Par auteur (30 jours)"</h3>
                    <ul class="jvs-liste">
                        {t.auteurs.into_iter().map(|a| view! {
                            <li class="jvs-ligne">
                                {format!(
                                    "{} : {} publication(s), {} avis envoyé(s)",
                                    a.auteur.unwrap_or_else(|| "Sans nom".into()), a.nb_publications, a.nb_avis
                                )}
                            </li>
                        }).collect_view()}
                    </ul>
                    <h3>{format!("Par niveau (7 jours, seuil : {})", t.seuil)}</h3>
                    <ul class="jvs-liste">
                        {t.niveaux.into_iter().map(|n| view! {
                            <li class="jvs-ligne">
                                {format!(
                                    "{} : {} avis en moyenne, {} famille(s) sur {} au seuil",
                                    n.niveau, format!("{:.1}", n.avis_moyens_7j).replace('.', ","), n.nb_au_dela, n.nb_familles
                                )}
                            </li>
                        }).collect_view()}
                    </ul>
                </details>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn PersonnelsSansCompte() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().personnels_sans_compte().await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <details class="ra-section">
                    <summary>{format!("{} personnel(s) sans compte : aucune publication ne les atteint", l.len())}</summary>
                    <ul>{l.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul>
                </details>
            }
            .into_any(),
            _ => ().into_any(),
        }}
    }
}
