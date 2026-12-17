//! **Études et activités du soir** (socle 41, lot I4) : créer, annuler, inscrire, pointer, signaler une absence à
//! l'étude. Page `/web/internat/temps`. Le serveur décide des droits, des places et de l'effet d'une absence (un fait de
//! liaison). Les élèves se choisissent parmi les internes de la nuit.

use std::collections::HashMap;

use chrono::Duration;
use ent_types::internat_vie::{PointageTempsDto, TempsDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

use super::confirme::BoutonConfirme;
use super::modele_demandes::{options_eleves, quand};
use super::modele_temps::{
    composer_temps, libelle_nature_temps, libelle_pointage, resume_inscrits, ton_pointage,
    NATURES_TEMPS,
};

#[component]
pub fn PageTempsInternat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let presents =
        LocalResource::new(move || async move { session::client().internat_presents().await });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let j = aujourdhui();
            session::client()
                .internat_temps(j, j + Duration::days(14))
                .await
        }
    });
    view! {
        <Title text="Internat : études et activités"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Études et activités du soir".to_string()
            sous_titre="Les deux prochaines semaines : inscrits, pointage, absences à l'étude.".to_string()
        />
        <FormTemps version=version/>
        {move || match (presents.get(), liste.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            (Some(Ok(p)), Some(Ok(l))) => {
                let eleves = options_eleves(&p);
                if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucune étude ni activité prévue."</p> }.into_any()
                } else {
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|t| view! { <LigneTemps t=t eleves=eleves.clone() version=version/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
    }
}

#[component]
fn FormTemps(version: RwSignal<u32>) -> impl IntoView {
    let nature = RwSignal::new("etude".to_string());
    let libelle = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let (h1, h2) = (
        RwSignal::new("19:00".to_string()),
        RwSignal::new("20:00".to_string()),
    );
    let places = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        libelle.set(String::new());
        version.update(|v| *v += 1);
    }));
    let natures: Vec<(String, String)> = NATURES_TEMPS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_temps(
            &nature.get_untracked(),
            &libelle.get_untracked(),
            &lieu.get_untracked(),
            &date.get_untracked(),
            &h1.get_untracked(),
            &h2.get_untracked(),
            &places.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().internat_creer_temps(&s).await?;
                    Ok("Créé.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="te-nouv">
            <h2 id="te-nouv">"Prévoir une étude ou une activité"</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="te-nature" libelle="Nature" valeur=nature options=natures/>
                <ChampTexte id="te-lib" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="te-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
                <ChampTexte id="te-date" libelle="Jour" valeur=date genre="date" requis=true/>
                <ChampTexte id="te-h1" libelle="Début (HH:MM)" valeur=h1 requis=true/>
                <ChampTexte id="te-h2" libelle="Fin (HH:MM)" valeur=h2 requis=true/>
                <ChampTexte id="te-places" libelle="Places (facultatif)" valeur=places inputmode="numeric"/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Créer"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn LigneTemps(t: TempsDto, eleves: Vec<(String, String)>, version: RwSignal<u32>) -> impl IntoView {
    let id = t.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let desactive = Signal::derive(move || ecriture.en_cours.get());
    let noms: HashMap<String, String> = eleves.iter().cloned().collect();
    let choix = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Choisir un élève…".to_string())];
    options.extend(eleves);
    let annule = t.statut == "annule" || t.statut == "annulee";
    let inscrits = t.pointages.clone();
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} · {}", libelle_nature_temps(&t.nature), t.libelle)}</span>
                <span class="ui-liste__detail">{format!("{} au {}{}", quand(t.debut), quand(t.fin), t.lieu.as_ref().map(|l| format!(" · {l}")).unwrap_or_default())}</span>
                <span class="ui-liste__detail">{resume_inscrits(&t)}</span>
                {annule.then(|| view! { <span class="ui-liste__detail"><Badge libelle="Annulé"/></span> })}
                {inscrits.into_iter().map(|p| {
                    let eleve = p.eleve_id;
                    let nom = if p.protege {
                        "Élève protégé".to_string()
                    } else {
                        noms.get(&eleve.to_string()).cloned().unwrap_or_else(|| "Interne".to_string())
                    };
                    let pointage = p.pointage.clone();
                    let pointer = move |etat: &'static str| {
                        let corps = PointageTempsDto { eleve_id: eleve, etat: etat.to_string() };
                        ecriture.lancer(async move {
                            session::client().internat_pointer_temps(id, &corps).await?;
                            Ok("Pointage enregistré.".to_string())
                        });
                    };
                    view! {
                        <span class="ui-liste__detail">
                            {nom}" "
                            <Badge libelle=libelle_pointage(pointage.as_deref()) ton=ton_pointage(pointage.as_deref())/>
                            {(!annule).then(|| view! {
                                <span role="group" aria-label="Pointer">
                                    <Bouton variante=Variante::Secondaire desactive=desactive on_click=Callback::new(move |_| pointer("present"))>"Présent"</Bouton>
                                    <Bouton variante=Variante::Secondaire desactive=desactive on_click=Callback::new(move |_| pointer("absent"))>"Absent"</Bouton>
                                </span>
                            })}
                            {(!annule && t.nature == "etude").then(|| view! {
                                <BoutonConfirme id=format!("te-ab-{id}-{eleve}") libelle="Signaler l'absence" titre="Signaler l'absence à l'étude"
                                    message="Un fait sera transmis à la vie scolaire de jour. Continuer ?" desactive=desactive
                                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().internat_absence_etude(id, eleve).await?;
                                        Ok("Absence signalée.".to_string())
                                    }))/>
                            })}
                        </span>
                    }
                }).collect_view()}
            </div>
            <RetourEcriture ecriture=ecriture/>
            {(!annule).then(|| view! {
                <div class="ui-liste__actions" role="group" aria-label="Gestes">
                    <Selection id=format!("te-el-{id}") libelle="Élève à inscrire" valeur=choix options=options/>
                    <Bouton variante=Variante::Secondaire
                        desactive=Signal::derive(move || ecriture.en_cours.get() || choix.get().is_empty())
                        on_click=Callback::new(move |_| if let Ok(e) = Uuid::parse_str(&choix.get_untracked()) {
                            ecriture.lancer(async move {
                                session::client().internat_inscrire_temps(id, e, true).await?;
                                Ok("Élève inscrit.".to_string())
                            });
                        })>
                        "Inscrire"
                    </Bouton>
                    <BoutonConfirme id=format!("te-an-{id}") libelle="Annuler" titre="Annuler" danger=true
                        message="L'étude ou l'activité sera annulée pour tous les inscrits. Continuer ?" desactive=desactive
                        on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().internat_annuler_temps(id).await?;
                            Ok("Annulé.".to_string())
                        }))/>
                </div>
            })}
        </li>
    }
}
