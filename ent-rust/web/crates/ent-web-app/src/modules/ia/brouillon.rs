//! **Carte de brouillon de l'assistant** (socle 30, lot CH3b) : l'aperçu d'une action préparée, à confirmer, modifier ou abandonner.
//!
//! Règles d'écran : l'aperçu est **écrit par le serveur** (jamais par le modèle) et rendu en texte ; la confirmation ne transmet **aucun
//! paramètre** ; si l'état a changé depuis l'aperçu, rien n'est exécuté et le nouvel aperçu s'affiche ; un message tapé dans une
//! conversation ne confirme jamais rien : seul ce bouton confirme. Mention « préparé par l'assistant » toujours visible.

use ent_web_api::ia_types::{BrouillonIaDto, IssueConfirmationIaDto};
use ent_web_ui::{Alerte, Badge, Bouton, Case, EnTetePage, Niveau, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use super::modele::{etat_brouillon_lisible, peut_confirmer};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageBrouillonIa() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let requete = use_query_map();
    let plan = Memo::new(move |_| {
        requete
            .with(|q| q.get("plan"))
            .and_then(|p| p.parse::<Uuid>().ok())
    });
    let version = RwSignal::new(0u32);
    let charge = LocalResource::new(move || {
        let _ = version.get();
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().ia_brouillon(i).await,
                None => Err(ent_web_api::ApiError::Introuvable(
                    "brouillon invalide".into(),
                )),
            }
        }
    });
    view! {
        <Title text="Action préparée par l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Action préparée par l'assistant".to_string()
            sous_titre="Vérifiez l'aperçu : rien n'est fait tant que vous n'avez pas confirmé.".to_string()
        />
        {move || match charge.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'aperçu…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok(b)) => view! { <CarteBrouillon b=b version=version/> }.into_any(),
        }}
        {move || plan.get().map(|p| view! {
            <p><a href=format!("{}/{p}", super::plans::RACINE)>"Revenir à l'enchaînement"</a></p>
        })}
    }
}

#[component]
fn CarteBrouillon(b: BrouillonIaDto, version: RwSignal<u32>) -> impl IntoView {
    let id = b.id;
    let issue = RwSignal::new(None::<IssueConfirmationIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = peut_confirmer(&b.etat);
    let confirmer = move |_| {
        ecriture.lancer(async move {
            session::client().ia_confirmer_brouillon(id).await.map(|r| {
                let msg = if r.issue == "execute" {
                    "Action effectuée.".to_string()
                } else {
                    "L'état a changé depuis l'aperçu : rien n'a été fait.".to_string()
                };
                issue.set(Some(r));
                msg
            })
        });
    };
    let abandonner = move |_| {
        ecriture.lancer(async move {
            session::client()
                .ia_abandonner_brouillon(id)
                .await
                .map(|_| "Brouillon abandonné.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Alerte niveau=Niveau::Info titre=b.mention.clone()/>
        <section class="classe-section ia-section" aria-labelledby="ia-brouillon">
            <h2 id="ia-brouillon">"Préparé par l'assistant "
                <Badge libelle=etat_brouillon_lisible(&b.etat) ton=if ouvert { TonEtat::Info } else { TonEtat::Neutre }/>
            </h2>
            // Rendu en texte seulement : l'aperçu vient du serveur, jamais du modèle.
            <p class="ia-reponse">{b.apercu.clone()}</p>
            {(!b.elements.is_empty()).then(|| view! {
                <ul class="ia-taches">
                    {b.elements.iter().map(|e| {
                        let coche = RwSignal::new(e.retenu);
                        let rang = e.rang;
                        view! {
                            <li class="ia-tache">
                                <Case id=format!("ia-el-{rang}") libelle=e.apercu.clone() coche=coche desactive=Signal::derive(move || !ouvert)/>
                                <Bouton variante=Variante::Secondaire
                                    on_click=Callback::new(move |_| {
                                        let nouveau = !coche.get();
                                        coche.set(nouveau);
                                        ecriture.lancer(async move {
                                            session::client().ia_retenir_element(id, rang, nouveau).await.map(|_| "Sélection enregistrée.".to_string())
                                        });
                                    })>
                                    "Enregistrer le choix"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {move || issue.get().and_then(|r| r.nouvel_apercu.map(|a| view! {
                <Alerte niveau=Niveau::Avertissement titre="L'état a changé depuis l'aperçu : rien n'a été fait.".to_string()>
                    <p class="ia-reponse">{a}</p>
                </Alerte>
            }))}
            {ouvert.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(abandonner)>"Abandonner"</Bouton>
            })}
            <p class="ia-mention">{format!("Valable jusqu'au {} (heure du serveur).", b.expire_le.format("%d/%m/%Y %H:%M"))}</p>
        </section>
    }
}
