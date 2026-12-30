//! **Questions sur l'établissement** : effectifs, absences, retards, moyennes, impayés. Calculées par l'ENT (`POST /copilote/ask`),
//! **sans modèle** : rien ne sort de l'ENT, et la question marche sans clé de fournisseur. Les droits sont ceux du serveur ; les
//! exemples proposés suivent seulement les droits de la personne.

use ent_web_api::ia_types::{ReponseCopiloteDto, RetourIaBody};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Variante};
use leptos::prelude::*;

use super::modele::{
    eleves_de_la_reponse, exemples_de_la_reponse, lien_de_la_reponse, suggestions, Portee,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn QuestionEtablissement() -> impl IntoView {
    let moteur = use_droits_moteur();
    let question = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<Result<ReponseCopiloteDto, String>>);
    let en_cours = RwSignal::new(false);
    let demander = move |q: String| {
        let q = q.trim().to_string();
        if q.is_empty() || en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        reponse.set(None);
        leptos::task::spawn_local(async move {
            let r = session::client()
                .copilote_demander(&q)
                .await
                .map_err(message_echec);
            reponse.set(Some(r));
            en_cours.set(false);
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        demander(question.get_untracked());
    };
    let exemples = Memo::new(move |_| {
        moteur.with(|m| {
            suggestions(|d, p| match p {
                Portee::Perimetre => m.a(d),
                Portee::Etablissement => m.a_etablissement(d),
            })
        })
    });
    view! {
        <Show when=move || !exemples.get().is_empty()>
            <section class="classe-section ia-section" aria-labelledby="ia-question">
                <h2 id="ia-question">"Une question sur l'établissement"</h2>
                <form on:submit=envoyer novalidate=true>
                    <ChampTexte id="ia-question-texte" libelle="Votre question" valeur=question
                        aide="300 caractères au plus. La réponse vient des données de l'ENT, sans modèle de langage.".to_string()/>
                    <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>"Demander"</Bouton>
                </form>
                <ul class="ui-liste" aria-label="Exemples de questions">
                    {move || exemples.get().into_iter().map(|q| view! {
                        <li class="ui-liste__element">
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                question.set(q.to_string());
                                demander(q.to_string());
                            })>{q}</Bouton>
                        </li>
                    }).collect_view()}
                </ul>
                <div aria-live="polite">
                    {move || reponse.get().map(|r| match r {
                        Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                        Ok(r) => view! { <Reponse reponse=r/> }.into_any(),
                    })}
                </div>
            </section>
        </Show>
    }
}

#[component]
fn Reponse(reponse: ReponseCopiloteDto) -> impl IntoView {
    let moteur = use_droits_moteur();
    let journal = reponse.journal_id;
    let copie = RwSignal::new(false);
    let eleves = eleves_de_la_reponse(&reponse.donnees);
    let capacites = exemples_de_la_reponse(&reponse.donnees);
    let lien = lien_de_la_reponse(&reponse.donnees);
    let texte = reponse.reponse.clone();
    let copier = move |_| {
        #[cfg(target_arch = "wasm32")]
        if let Some(w) = web_sys::window() {
            let _ = w.navigator().clipboard().write_text(&texte);
            copie.set(true);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (&texte, copie);
    };
    view! {
        <p class="ia-reponse">{reponse.reponse.clone()}</p>
        {(!capacites.is_empty()).then(|| view! {
            <ul>{capacites.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}</ul>
        })}
        {(!eleves.is_empty()).then(|| view! {
            <ul class="ui-liste">
                {eleves.into_iter().map(|(lien, nom)| view! {
                    <li class="ui-liste__element">
                        {match lien {
                            Some(l) => view! { <a href=l>{nom}</a> }.into_any(),
                            None => view! { <span>{nom}</span> }.into_any(),
                        }}
                    </li>
                }).collect_view()}
            </ul>
        })}
        {lien.map(|(href, libelle)| view! { <p><a href=href>{libelle}</a></p> })}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(copier)>
            {move || if copie.get() { "Réponse copiée" } else { "Copier la réponse" }}
        </Bouton>
        {move || journal.filter(|_| moteur.with(|m| m.a("ia.utiliser"))).map(|id| view! { <Avis journal_id=id/> })}
    }
}

/// « Utile » ou « pas utile » avec un motif. La direction n'en voit que des comptes par fonction.
#[component]
pub(crate) fn Avis(journal_id: uuid::Uuid) -> impl IntoView {
    let preciser = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| preciser.set(false)));
    let poser = move |utile: bool, motif: Option<&'static str>| {
        let b = RetourIaBody {
            journal_id,
            utile,
            motif: motif.map(String::from),
        };
        ecriture.lancer(async move {
            session::client()
                .ia_retour_poser(&b)
                .await
                .map(|_| "Merci, votre avis est enregistré.".to_string())
        });
    };
    view! {
        <div class="ia-section" role="group" aria-label="Votre avis sur cette réponse">
            <span class="ia-mention">"Cette réponse vous a-t-elle servi ?"</span>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| poser(true, None))>"Utile"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| preciser.set(true))>"Pas utile"</Bouton>
            <Show when=move || preciser.get()>
                <p>"Pourquoi ?"</p>
                {MOTIFS_AVIS.iter().map(|&(code, libelle)| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| poser(false, Some(code)))>{libelle}</Bouton>
                }).collect_view()}
            </Show>
            <RetourEcriture ecriture=ecriture/>
        </div>
    }
}

const MOTIFS_AVIS: [(&str, &str); 5] = [
    ("inexact", "Réponse fausse"),
    ("incomplet", "Réponse incomplète"),
    ("inutilisable", "Pas ce que je demandais"),
    ("sensible", "Montre ce qu'elle ne devrait pas"),
    ("autre", "Autre raison"),
];
