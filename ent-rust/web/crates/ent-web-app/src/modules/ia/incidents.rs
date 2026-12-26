//! **Incidents d'accès à une conversation** (socle 30, lot CH5b, R-CH12) : une personne ouvre, **une autre** valide ; l'accès au contenu dure
//! 7 jours, chaque lecture est journalisée, l'auteur est informé et la conversation est gelée jusqu'à la clôture.
//!
//! Règles d'écran : aucun contenu n'est affiché tant que l'incident n'est pas validé ; le serveur juge (droit relu, ouvreur ≠ validateur,
//! auteur exclu) ; le texte d'une conversation est rendu **en texte** ; rien n'est gardé dans le navigateur ; le motif est une liste fermée.

use ent_web_api::ia_types::{
    ConversationCompleteIaDto, IncidentAuteurIaDto, IncidentIaDto, OuvrirIncidentIaBody,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    etat_incident_lisible, motif_incident_lisible, peut_clore_incident, peut_decider_incident,
    peut_lire_incident, MOTIFS_INCIDENT,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageIncidentsIa() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let charge = LocalResource::new(move || {
        let _ = version.get();
        async {
            let c = session::client();
            let i = c.ia_incidents().await?;
            let a = c.ia_incidents_me_concernant().await.unwrap_or_default();
            Ok::<_, ent_web_api::ApiError>((i, a))
        }
    });
    view! {
        <Title text="Incidents de l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Incidents d'accès aux conversations".to_string()
            sous_titre="L'accès au contenu d'une conversation exige deux personnes : l'une ouvre l'incident, une autre le valide. L'accès dure 7 jours, chaque lecture est journalisée et l'auteur est informé.".to_string()
        />
        {move || match charge.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des incidents…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok((incidents, concernant))) => view! {
                <OuvrirIncident version=version/>
                <ListeIncidents incidents=incidents version=version/>
                <IncidentsMeConcernant liste=concernant/>
            }.into_any(),
        }}
    }
}

#[component]
fn OuvrirIncident(version: RwSignal<u32>) -> impl IntoView {
    let conversation = RwSignal::new(String::new());
    let motif = RwSignal::new(MOTIFS_INCIDENT[0].0.to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        conversation.set(String::new());
        version.update(|v| *v += 1);
    }));
    let ouvrir = move |_| {
        let Ok(id) = conversation.get().trim().parse::<Uuid>() else {
            ecriture
                .erreur
                .set(Some("Identifiant de conversation invalide.".into()));
            return;
        };
        let b = OuvrirIncidentIaBody {
            conversation_id: id,
            motif: motif.get(),
        };
        ecriture.lancer(async move {
            session::client()
                .ia_ouvrir_incident(&b)
                .await
                .map(|_| "Incident ouvert : une autre personne doit le valider.".to_string())
        });
    };
    let options: Vec<(String, String)> = MOTIFS_INCIDENT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-incident-ouvrir">
            <h2 id="ia-incident-ouvrir">"Ouvrir un incident"</h2>
            <ChampTexte id="ia-incident-conv".to_string() libelle="Identifiant de la conversation".to_string() valeur=conversation requis=true
                aide="Communiqué par la personne qui signale l'incident. Le contenu reste fermé tant qu'un incident n'est pas validé par quelqu'un d'autre.".to_string()/>
            <Selection id="ia-incident-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true
                options=options/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(ouvrir)>"Ouvrir l'incident"</Bouton>
        </section>
    }
}

#[component]
fn ListeIncidents(incidents: Vec<IncidentIaDto>, version: RwSignal<u32>) -> impl IntoView {
    let lue = RwSignal::new(None::<ConversationCompleteIaDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    if incidents.is_empty() {
        return view! { <EtatVide titre="Aucun incident" message="Aucun accès exceptionnel n'a été demandé."/> }.into_any();
    }
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-incident-liste">
            <h2 id="ia-incident-liste">"Incidents"</h2>
            <ul class="ia-taches">
                {incidents.into_iter().map(|i| {
                    let id = i.id;
                    let etat = i.etat.clone();
                    let decider = move |action: &'static str| {
                        ecriture.lancer(async move {
                            session::client().ia_decider_incident(id, action).await.map(|_| "Décision enregistrée.".to_string())
                        });
                    };
                    view! {
                        <li class="ia-tache">
                            <p>
                                {motif_incident_lisible(&i.motif)}" · "
                                <Badge libelle=etat_incident_lisible(&i.etat) ton=if i.etat == "valide" { TonEtat::Info } else { TonEtat::Neutre }/>
                                {i.acces_jusqu_au.map(|d| format!(" · accès jusqu'au {}", d.format("%d/%m/%Y %H:%M")))}
                            </p>
                            {peut_decider_incident(&etat).then(|| view! {
                                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| decider("valider"))>"Valider (accès 7 jours)"</Bouton>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider("refuser"))>"Refuser"</Bouton>
                            })}
                            {peut_lire_incident(&etat).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().ia_incident_conversation(id).await.map(|c| {
                                            lue.set(Some(c));
                                            "Lecture journalisée.".to_string()
                                        })
                                    });
                                })>"Lire la conversation"</Bouton>
                            })}
                            {peut_clore_incident(&etat).then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider("clore"))>"Clore l'incident"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        {move || lue.get().map(|c| view! {
            <section class="classe-section ia-section" aria-labelledby="ia-incident-lecture">
                <h2 id="ia-incident-lecture">"Conversation lue pour l'incident"</h2>
                <Alerte niveau=Niveau::Avertissement titre="Lecture exceptionnelle, journalisée. L'auteur en est informé.".to_string()/>
                <ul class="ia-taches">
                    {c.messages.into_iter().map(|m| view! {
                        // Rendu en texte seulement.
                        <li class="ia-tache"><strong>{super::modele::auteur_lisible(&m.auteur)}</strong>" : "{m.contenu}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }.into_any()
}

#[component]
fn IncidentsMeConcernant(liste: Vec<IncidentAuteurIaDto>) -> impl IntoView {
    (!liste.is_empty()).then(|| view! {
        <section class="classe-section ia-section" aria-labelledby="ia-incident-moi">
            <h2 id="ia-incident-moi">"Incidents qui concernent mes conversations"</h2>
            <Alerte niveau=Niveau::Info titre="Un incident a été ouvert sur l'une de vos conversations : elle est conservée jusqu'à sa clôture.".to_string()/>
            <ul class="ia-taches">
                {liste.into_iter().map(|i| view! {
                    <li class="ia-tache">
                        {motif_incident_lisible(&i.motif)}" · "{etat_incident_lisible(&i.etat)}
                        {format!(" · ouvert le {}", i.ouvert_le.format("%d/%m/%Y"))}
                    </li>
                }).collect_view()}
            </ul>
        </section>
    })
}
