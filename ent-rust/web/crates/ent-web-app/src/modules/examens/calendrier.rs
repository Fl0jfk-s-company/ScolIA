//! Calendrier national des examens (socle 38, EX1) : `/web/examens/calendrier`. Chaque date nationale est un paramètre
//! **daté et sourcé** (R-EX2) ; corriger une date en crée une nouvelle et retire l'ancienne, rien n'est écrasé en
//! silence (R-EX5). Lecture et écriture : `examens.session_gerer`, décidé par le serveur.

use ent_types::examens::DateExamenDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardeExamens;
use super::modele::{
    brouillon_depuis_date, date_courte, delai_texte, libelle_nature_date, options_nature_date,
    valider_date, BrouillonDate,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageCalendrierExamens() -> impl IntoView {
    view! {
        <Title text="Calendrier national des examens"/>
        <GardeExamens titre="Calendrier national" sous_titre="Les dates officielles qui rythment les examens, chacune avec sa source.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dates = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_calendrier(None).await }
    });
    // La date en cours de correction : le formulaire s'y remplit, l'envoi indique la date remplacée.
    let correction = RwSignal::new(None::<DateExamenDto>);
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Calendrier national"</span>
        </nav>
        <RetourEcriture ecriture=ecriture/>
        {move || match dates.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du calendrier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dates.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune date" message="Aucune date nationale n'est saisie pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ListeDates l=l correction=correction ecriture=ecriture/> }.into_any(),
        }}
        {move || moteur.get().a("examens.session_gerer").then(|| view! {
            <FormulaireDate correction=correction ecriture=ecriture/>
        })}
    }
}

#[component]
fn ListeDates(
    mut l: Vec<DateExamenDto>,
    correction: RwSignal<Option<DateExamenDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let jour = aujourdhui();
    l.sort_by_key(|d| (d.le, d.heure));
    view! {
        <section aria-labelledby="exa-cal-liste">
            <h2 id="exa-cal-liste" class="vs-section-titre">"Dates de l'année"</h2>
            <ul class="jvs-liste">
                {l.into_iter().map(|d| {
                    let passee = d.le < jour;
                    let id = d.id;
                    let d_corr = d.clone();
                    let lib = d.libelle.clone();
                    let lib2 = d.libelle.clone();
                    view! {
                        <li class="jvs-ligne exa-ligne">
                            <h3 class="exa-ligne__titre">{d.libelle.clone()}</h3>
                            <Badge libelle=if passee { "Passée".to_string() } else { delai_texte(d.le, jour) }
                                ton=if passee { TonEtat::Neutre } else { TonEtat::Info }/>
                            <p class="texte-attenue">{format!(
                                "{} · {}{}",
                                libelle_nature_date(&d.nature),
                                date_courte(d.le),
                                d.heure.map(|h| format!(" à {}", h.format("%Hh%M"))).unwrap_or_default()
                            )}</p>
                            <p class="texte-attenue">{format!("Source : {}", d.source)}</p>
                            {move || moteur.get().a("examens.session_gerer").then(|| {
                                let d_corr = d_corr.clone();
                                let lib = lib.clone();
                                let lib2 = lib2.clone();
                                view! {
                                    <div class="exa-actions">
                                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Corriger la date : {lib}")
                                            on_click=Callback::new(move |_| correction.set(Some(d_corr.clone())))>"Corriger"</Bouton>
                                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Retirer la date : {lib2}")
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session_web::client().examens_date_retirer(id).await?;
                                                Ok("Date retirée.".to_string())
                                            }))>"Retirer"</Bouton>
                                    </div>
                                }
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn FormulaireDate(
    correction: RwSignal<Option<DateExamenDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let nature = RwSignal::new("autre".to_string());
    let le = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if let Some(d) = correction.get() {
            let b = brouillon_depuis_date(&d);
            nature.set(b.nature);
            le.set(b.le);
            heure.set(b.heure);
            libelle.set(b.libelle);
            source.set(b.source);
        }
    });
    let vider = move || {
        le.set(String::new());
        heure.set(String::new());
        libelle.set(String::new());
        source.set(String::new());
        correction.set(None);
    };
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonDate {
            nature: nature.get_untracked(),
            le: le.get_untracked(),
            heure: heure.get_untracked(),
            libelle: libelle.get_untracked(),
            source: source.get_untracked(),
        };
        let remplace: Option<Uuid> = correction.get_untracked().map(|d| d.id);
        match valider_date(&b, remplace) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_date_ajouter(&n).await?;
                    vider();
                    Ok(if remplace.is_some() {
                        "Date corrigée."
                    } else {
                        "Date ajoutée."
                    }
                    .to_string())
                });
            }
        }
    };
    view! {
        <section aria-labelledby="exa-cal-form">
            <h2 id="exa-cal-form" class="vs-section-titre">
                {move || if correction.with(Option::is_some) { "Corriger une date" } else { "Ajouter une date" }}
            </h2>
            {move || correction.with(Option::is_some).then(|| view! {
                <Alerte niveau=Niveau::Info titre="La date corrigée sera retirée du calendrier et remplacée par celle-ci."/>
            })}
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="exa-d-nature" libelle="Nature" valeur=nature options=options_nature_date() requis=true/>
                <ChampTexte id="exa-d-le" libelle="Date" valeur=le genre="date" requis=true/>
                <ChampTexte id="exa-d-heure" libelle="Heure (facultative)" valeur=heure genre="time"/>
                <ChampTexte id="exa-d-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="exa-d-source" libelle="Source" valeur=source requis=true
                    aide="Le texte officiel qui fixe la date (note de service, calendrier du ministère…)."/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="exa-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                        {move || if correction.with(Option::is_some) { "Enregistrer la correction" } else { "Ajouter la date" }}
                    </Bouton>
                    {move || correction.with(Option::is_some).then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { vider(); erreur.set(None); })>"Annuler la correction"</Bouton>
                    })}
                </div>
            </form>
        </section>
    }
}
