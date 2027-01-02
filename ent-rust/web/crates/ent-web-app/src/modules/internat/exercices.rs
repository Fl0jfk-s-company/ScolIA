//! **Exercices de sécurité** (socle 41, lot I5) : ce qui reste à faire par bâtiment, le registre, l'enregistrement d'un
//! exercice (évacuation, confinement, alerte réelle). Page `/web/internat/exercices`.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/securite/exercices` et `/a-faire`. Le serveur calcule l'écart
//! entre les attendus et les présents comptés ; un exercice enregistré ne se modifie pas ici (une correction est un fait
//! qui le remplace, avec motif).

use chrono::Duration;
use ent_types::internat_securite::ExercicesAFaireDto;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

use super::modele_demandes::quand;
use super::modele_exercices::{
    composer_exercice, duree_lisible, libelle_type_exercice, resume_effectifs, TYPES_EXERCICE,
};

#[component]
pub fn PageExercicesInternat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let a_faire =
        LocalResource::new(
            move || async move { session::client().internat_exercices_a_faire().await },
        );
    let registre = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let j = aujourdhui();
            session::client()
                .internat_exercices(j - Duration::days(365), j)
                .await
        }
    });
    view! {
        <Title text="Internat : exercices de sécurité"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Exercices de sécurité".to_string()
            sous_titre="Évacuations, confinements et alertes réelles, avec le comptage des présents.".to_string()
        />
        {move || match a_faire.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_faire.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <AFaire l=l.clone()/>
                <FormExercice batiments=l version=version/>
            }.into_any(),
        }}
        <p><a href="/web/api/internat/securite/presents-prevus/pdf" download="presents-prevus.pdf">"Liste des présents prévus cette nuit (PDF)"</a></p>
        <section class="classe-section" aria-labelledby="ex-reg">
            <h2 id="ex-reg">"Registre (12 derniers mois)"</h2>
            {move || {
                let j = aujourdhui();
                let adresse = format!("/web/api/internat/securite/exercices/csv?du={}&au={j}", j - Duration::days(365));
                view! { <p><a href=adresse download="exercices-internat.csv">"Exporter le registre (CSV)"</a></p> }
            }}
            {move || match registre.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun exercice enregistré sur la période."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|e| {
                            let effectifs = resume_effectifs(&e);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">
                                            {format!("{} · {}", libelle_type_exercice(&e.type_exercice), e.batiment_libelle.clone().unwrap_or_else(|| "Bâtiment".into()))}
                                        </span>
                                        <span class="ui-liste__detail">{format!("{} · {}", quand(e.a), duree_lisible(e.duree_secondes))}</span>
                                        {e.de_nuit.then(|| view! { <span class="ui-liste__detail"><Badge libelle="De nuit"/></span> })}
                                        {e.remplace.then(|| view! { <span class="ui-liste__detail">"Remplacé par une correction."</span> })}
                                        {effectifs.map(|t| view! { <span class="ui-liste__detail">{t}</span> })}
                                        {e.observations.clone().map(|o| view! { <span class="ui-liste__detail">{o}</span> })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn AFaire(l: Vec<ExercicesAFaireDto>) -> impl IntoView {
    view! {
        <section class="classe-section" aria-labelledby="ex-af">
            <h2 id="ex-af">"À faire"</h2>
            {if l.is_empty() {
                view! { <p class="texte-attenue">"Aucun bâtiment d'internat n'est suivi."</p> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|x| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{x.batiment_libelle.clone().unwrap_or_else(|| "Bâtiment".into())}</span>
                                    <span class="ui-liste__detail">
                                        {format!("Premier exercice avant le {} ({})", date_longue(x.echeance_premier_mois), x.premier_mois)}
                                    </span>
                                    <span class="ui-liste__detail">
                                        {format!("Exercices de nuit faits : {} ; deux de nuit avant le {} ({})", x.exercices_de_nuit, date_longue(x.echeance_deux_de_nuit), x.deux_de_nuit)}
                                    </span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn FormExercice(batiments: Vec<ExercicesAFaireDto>, version: RwSignal<u32>) -> impl IntoView {
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(batiments.iter().map(|b| {
        (
            b.batiment_id.to_string(),
            b.batiment_libelle
                .clone()
                .unwrap_or_else(|| "Bâtiment".into()),
        )
    }));
    let batiment = RwSignal::new(String::new());
    let genre = RwSignal::new("evacuation".to_string());
    let date = RwSignal::new(String::new());
    let heure = RwSignal::new("21:00".to_string());
    let minutes = RwSignal::new("5".to_string());
    let presents = RwSignal::new(String::new());
    let obs = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        obs.set(String::new());
        presents.set(String::new());
        version.update(|v| *v += 1);
    }));
    let types: Vec<(String, String)> = TYPES_EXERCICE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_exercice(
            &batiment.get_untracked(),
            &genre.get_untracked(),
            &date.get_untracked(),
            &heure.get_untracked(),
            &minutes.get_untracked(),
            &presents.get_untracked(),
            &obs.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().internat_enregistrer_exercice(&s).await?;
                    Ok("Exercice enregistré.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="ex-nouv">
            <h2 id="ex-nouv">"Enregistrer un exercice"</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="ex-bat" libelle="Bâtiment" valeur=batiment options=options/>
                <Selection id="ex-type" libelle="Type" valeur=genre options=types/>
                <ChampTexte id="ex-date" libelle="Date" valeur=date genre="date" requis=true/>
                <ChampTexte id="ex-heure" libelle="Heure (HH:MM)" valeur=heure requis=true/>
                <ChampTexte id="ex-min" libelle="Durée (minutes)" valeur=minutes requis=true inputmode="numeric"/>
                <ChampTexte id="ex-pres" libelle="Présents comptés (facultatif)" valeur=presents inputmode="numeric"/>
                <ZoneTexte id="ex-obs" libelle="Observations (facultatif)" valeur=obs/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer l'exercice"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
