//! Nature de demande d'une sortie : choisie par le porteur, liste réglée par la direction (avec des choix par défaut).

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn NatureSortie(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().voyage_nature(id).await });
    let choix = RwSignal::new(String::new());
    let liste = RwSignal::new(String::new());
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de la nature…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(v)) => {
                choix.set(v.nature.clone().unwrap_or_default());
                liste.set(v.choix.join("\n"));
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Non précisée".to_string()))
                    .chain(v.choix.iter().map(|n| (n.clone(), n.clone())))
                    .collect();
                view! {
                    <section aria-labelledby="voy-nature">
                        <h2 id="voy-nature" class="vs-section-titre">"Nature de la demande"</h2>
                        {if v.peut_choisir {
                            view! {
                                <Selection id="voy-nature-choix" libelle="Nature" valeur=choix options=options/>
                                <div class="voy-actions">
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let n = choix.get_untracked();
                                        ecriture.lancer(async move {
                                            session::client().voyage_nature_choisir(id, Some(n)).await?;
                                            donnees.refetch();
                                            Ok("Nature enregistrée.".to_string())
                                        })
                                    })>"Enregistrer la nature"</Bouton>
                                </div>
                            }.into_any()
                        } else {
                            view! { <p>{v.nature.clone().unwrap_or_else(|| "Non précisée".into())}</p> }.into_any()
                        }}
                        {v.peut_regler.then(|| view! {
                            <details>
                                <summary>"Régler la liste de l'établissement"</summary>
                                <ZoneTexte id="voy-natures-liste" libelle="Une nature par ligne" valeur=liste/>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let l: Vec<String> = liste.get_untracked().lines().map(str::to_string).collect();
                                    ecriture.lancer(async move {
                                        session::client().voyages_natures_regler(l).await?;
                                        donnees.refetch();
                                        Ok("Liste enregistrée.".to_string())
                                    })
                                })>"Enregistrer la liste"</Bouton>
                            </details>
                        })}
                    </section>
                }.into_any()
            }
        }}
    }
}
