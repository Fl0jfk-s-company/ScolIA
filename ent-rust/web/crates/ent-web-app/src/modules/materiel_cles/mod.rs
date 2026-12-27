//! Clés et casiers (socle 44, lot RM5). Chacun voit « mes clés, mon casier » ; les sections de gestion n'apparaissent
//! que si le serveur accepte la lecture (aucune règle de droit ici).

mod casiers;
mod cles;
mod modele;

use ent_web_ui::{Bouton, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageCles() -> impl IntoView {
    let miennes = LocalResource::new(|| async { session::client().cles_miennes().await });
    let tableau = LocalResource::new(|| async { session::client().cles_tableau().await });
    let casiers = LocalResource::new(|| async { session::client().casiers_tableau().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        miennes.refetch();
        tableau.refetch();
        casiers.refetch();
    }));
    view! {
        <Title text="Clés et casiers"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Clés et casiers".to_string()
            sous_titre="Ce que je détiens, et ce qui est à gérer.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="cles-miennes">
            <h2 id="cles-miennes" class="vs-section-titre">"Mes clés et mon casier"</h2>
            {move || match miennes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| miennes.refetch())/> }.into_any(),
                Some(Ok(m)) if m.cles.is_empty() && m.casiers.is_empty() => view! { <p class="texte-attenue">"Ni clé ni casier à votre nom."</p> }.into_any(),
                Some(Ok(m)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {m.cles.into_iter().map(|c| {
                            let id = c.pret_id;
                            let texte = format!("{} · {} · à rendre le {}", c.etiquette, c.libelle, c.retour_prevu.format("%d/%m/%Y"));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {(!c.recue).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cles_accuser(id).await?;
                                                Ok("Réception confirmée.".to_string())
                                            })
                                        })>"J'ai bien reçu cette clé"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                        {m.casiers.into_iter().map(|c| view! {
                            <li class="voy-ligne">
                                <span>{format!("Casier {}{}", c.numero, c.lieu_libelle.map(|l| format!(" · {l}")).unwrap_or_default())}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || tableau.get().and_then(Result::ok).map(|t| view! { <cles::Gestion t=t ecriture=ecriture/> })}
        {move || casiers.get().and_then(Result::ok).map(|t| view! { <casiers::Gestion t=t ecriture=ecriture/> })}
    }
}
