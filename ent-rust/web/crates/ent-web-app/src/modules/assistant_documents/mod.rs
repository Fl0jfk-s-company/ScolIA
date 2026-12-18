//! **Documents de l'établissement** (socle 30, lot CH7b) : chercher ou poser une question à l'assistant, qui ne répond qu'à partir des
//! documents **publiés pour vous** (validés par une autre personne, au bon public, non retirés). Les sources sont toujours montrées ; sans
//! document, l'assistant n'invente rien. La gestion (publier, valider, retirer) est réservée à `ia.parametrer` : le serveur juge, l'écran
//! n'affiche la gestion que si la liste est accordée.
//!
//! Règles d'écran : texte rendu **en texte** (jamais en HTML), rien gardé dans le navigateur, mention « assistant automatique » visible.

use ent_types::ia_documents::{
    CreerDocumentIaBody, DocumentGereIa, QuestionDocumentIaBody, ReponseDocumentIa,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

mod modele;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use modele::{
    entree_document_recevable, etat_document_lisible, peut_retirer_document, peut_valider_document,
    public_document_lisible, question_documents_recevable, PUBLICS_DOCUMENT,
};

const MENTION: &str = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser.";

#[component]
pub fn PageAssistantDocuments() -> impl IntoView {
    view! {
        <Title text="Documents de l'établissement"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Documents de l'établissement".to_string()
            sous_titre="Posez une question : l'assistant s'appuie uniquement sur les documents publiés pour vous, et vous montre ses sources.".to_string()
        />
        <Alerte niveau=Niveau::Info titre=MENTION.to_string()/>
        <Question/>
        <Gestion/>
    }
}

#[component]
fn Question() -> impl IntoView {
    let question = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<ReponseDocumentIa>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lancer = move |avec_assistant: bool| {
        if let Err(m) = question_documents_recevable(&question.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = QuestionDocumentIaBody {
            question: question.get().trim().to_string(),
        };
        ecriture.lancer(async move {
            let c = session::client();
            let r = if avec_assistant {
                c.ia_documents_question(&b).await
            } else {
                c.ia_documents_rechercher(&b).await
            };
            r.map(|r| {
                let msg = if r.sources.is_empty() {
                    "Aucun document publié ne correspond.".to_string()
                } else {
                    format!("{} document(s) trouvé(s).", r.sources.len())
                };
                reponse.set(Some(r));
                msg
            })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-doc-question">
            <h2 id="ia-doc-question">"Votre question"</h2>
            <ChampTexte id="ia-doc-q".to_string() libelle="Que cherchez-vous ?".to_string() valeur=question requis=true
                aide="Quelques mots suffisent. Seul ce texte est transmis à l'assistant, avec les extraits des documents publiés pour vous.".to_string()/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| lancer(true))>"Demander à l'assistant"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| lancer(false))>"Chercher seulement"</Bouton>
        </section>
        {move || reponse.get().map(|r| view! {
            <section class="classe-section ia-section" aria-labelledby="ia-doc-reponse">
                <h2 id="ia-doc-reponse">"Réponse"</h2>
                {match r.reponse.clone() {
                    Some(t) => view! { <p class="ia-reponse">{t}</p> }.into_any(),
                    None if r.sources.is_empty() => view! {
                        <EtatVide titre="Rien dans les documents publiés"
                            message="Aucun document publié pour vous ne répond à cette question. L'assistant n'invente pas de réponse : adressez-vous à l'établissement."/>
                    }.into_any(),
                    None => view! { <p>"Voici les documents qui correspondent à votre recherche."</p> }.into_any(),
                }}
                <ul class="ia-taches">
                    {r.sources.into_iter().map(|d| view! {
                        <li class="ia-tache"><p><strong>{d.titre}</strong></p><p>{d.extrait}</p></li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// Gestion : visible seulement si le serveur accorde la liste (`ia.parametrer`).
#[component]
fn Gestion() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let charge = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().ia_documents().await }
    });
    view! {
        {move || match charge.get() {
            Some(Ok(l)) => view! { <Publier version=version/><ListeDocuments liste=l version=version/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Publier(version: RwSignal<u32>) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let public = RwSignal::new(PUBLICS_DOCUMENT[0].0.to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        titre.set(String::new());
        texte.set(String::new());
        version.update(|v| *v += 1);
    }));
    let creer = move |_| {
        if let Err(m) = entree_document_recevable(&titre.get(), &texte.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = CreerDocumentIaBody {
            titre: titre.get().trim().to_string(),
            public_vise: public.get(),
            texte: texte.get().trim().to_string(),
            document_source_id: None,
        };
        ecriture.lancer(async move {
            session::client().ia_document_creer(&b).await.map(|_| {
                "Entrée créée : une autre personne doit la valider avant qu'elle soit servie."
                    .to_string()
            })
        });
    };
    let options: Vec<(String, String)> = PUBLICS_DOCUMENT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-doc-publier">
            <h2 id="ia-doc-publier">"Publier un document pour l'assistant"</h2>
            <ChampTexte id="ia-doc-titre".to_string() libelle="Titre".to_string() valeur=titre requis=true/>
            <Selection id="ia-doc-public".to_string() libelle="Public visé".to_string() valeur=public requis=true options=options/>
            <ZoneTexte id="ia-doc-texte".to_string() libelle="Texte du document".to_string() valeur=texte requis=true
                aide="20 000 caractères au plus. Texte public uniquement : aucune donnée d'élève ni de personne. Un texte contenant des consignes adressées à une IA est refusé. Il ne se modifie pas : retirez-le et republiez.".to_string()/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(creer)>"Créer l'entrée"</Bouton>
        </section>
    }
}

#[component]
fn ListeDocuments(liste: Vec<DocumentGereIa>, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucune entrée" message="Aucun document n'a encore été publié pour l'assistant."/> }.into_any();
    }
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-doc-liste">
            <h2 id="ia-doc-liste">"Entrées de l'établissement"</h2>
            <ul class="ia-taches">
                {liste.into_iter().map(|d| {
                    let id = d.id;
                    let agir = move |action: &'static str| {
                        ecriture.lancer(async move {
                            session::client().ia_document_decider(id, action).await.map(|_| "Enregistré.".to_string())
                        });
                    };
                    let texte = RwSignal::new(None::<String>);
                    let lire = move |_| {
                        leptos::task::spawn_local(async move {
                            if let Ok(v) = session::client().ia_document_texte(id).await {
                                texte.set(v.get("texte").and_then(|t| t.as_str()).map(str::to_string));
                            }
                        });
                    };
                    view! {
                        <li class="ia-tache">
                            <p>
                                <strong>{d.titre.clone()}</strong>" · "{public_document_lisible(&d.public_vise)}" · "
                                <Badge libelle=etat_document_lisible(&d.etat) ton=if d.etat == "validee" { TonEtat::Ok } else { TonEtat::Neutre }/>
                            </p>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(lire)>"Lire le texte"</Bouton>
                            {move || texte.get().map(|t| view! { <p class="ia-reponse">{t}</p> })}
                            {peut_valider_document(&d.etat).then(|| view! {
                                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| agir("valider"))>"Valider (autre personne que l'auteur)"</Bouton>
                            })}
                            {peut_retirer_document(&d.etat).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| agir("retirer"))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }.into_any()
}
