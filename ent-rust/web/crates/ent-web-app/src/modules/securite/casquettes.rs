//! « Changer d'espace » (socle 6, P2, PRS-29) : une personne qui est à la fois du personnel et parent choisit l'espace
//! dans lequel elle travaille. Un seul à la fois : ses droits ne se mélangent jamais.

use ent_web_ui::{Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageEspaces() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().casquettes().await });
    // Rechargement complet : menus, droits et données de l'ancien espace disparaissent de la page.
    let ecriture = Ecriture::nouveau(Callback::new(|_| {
        let _ = window().location().set_href("/web");
    }));
    view! {
        <Title text="Changer d'espace"/>
        <EnTetePage
            titre="Changer d'espace".to_string()
            sous_titre="Votre compte ouvre plusieurs espaces. Vous n'en utilisez qu'un à la fois.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos espaces…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.casquettes.len() < 2 => {
                view! { <EtatVide titre="Un seul espace" message="Votre compte n'ouvre qu'un espace dans cet établissement."/> }.into_any()
            }
            Some(Ok(l)) => view! {
                <ul class="securite__liste">
                    {l.casquettes.into_iter().map(|c| {
                        let code = c.code.clone();
                        let libelle = c.libelle.clone();
                        view! {
                            <li class="securite__element">
                                <strong>{c.libelle.clone()}</strong>
                                {if c.active {
                                    view! { <span>"Espace actuel"</span> }.into_any()
                                } else {
                                    view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let code = code.clone();
                                            let libelle = libelle.clone();
                                            ecriture.lancer(async move {
                                                session::client().basculer_casquette(&code).await?;
                                                Ok(format!("{libelle} ouvert."))
                                            });
                                        })>"Ouvrir cet espace"</Bouton>
                                    }.into_any()
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
