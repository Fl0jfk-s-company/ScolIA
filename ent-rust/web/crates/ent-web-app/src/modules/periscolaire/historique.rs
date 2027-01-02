//! Vie d'une ligne de car (socle 43, PS10) : historique, incidents, exercices d'évacuation, et comptes du covoiturage
//! à regarder. Aucun nom d'élève.

use chrono::NaiveDate;
use ent_types::periscolaire_services::{ExerciceCarBody, IncidentLigneBody};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

const NATURES: [(&str, &str); 5] = [
    ("comportement", "Comportement"),
    ("accident", "Accident"),
    ("vehicule", "Véhicule"),
    ("conducteur", "Conducteur"),
    ("autre", "Autre"),
];

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

#[component]
pub(super) fn HistoriqueLigne(ligne: Uuid, gerer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let faits = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().transports_historique(ligne).await }
    });
    view! {
        <div class="per-section">
            <h3 class="vs-section-titre">"Historique de la ligne (douze mois)"</h3>
            <RetourEcriture ecriture=ecriture/>
            {move || match faits.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| faits.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Rien à signaler sur cette ligne."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="per-liste">
                        {l.into_iter().map(|f| view! { <li>{format!("{} : {}", f.jour.format("%d/%m/%Y"), f.texte)}</li> }).collect_view()}
                    </ul>
                    <p><a href=format!("/web/api/transports/lignes/{ligne}/historique.csv") download="ligne.csv">
                        "Télécharger pour l'autorité organisatrice"
                    </a></p>
                }.into_any(),
            }}
            {gerer.then(|| view! {
                <Incident ligne=ligne ecriture=ecriture/>
                <Exercice ligne=ligne ecriture=ecriture/>
            })}
        </div>
    }
}

#[component]
fn Incident(ligne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let nature = RwSignal::new("comportement".to_string());
    let description = RwSignal::new(String::new());
    let noter = Callback::new(move |_| {
        let Some(jour) = date(&jour.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Saisissez un jour valide.".into()));
            return;
        };
        let b = IncidentLigneBody {
            jour,
            nature: nature.get_untracked(),
            description: description.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .transports_noter_incident(ligne, &b)
                .await?;
            description.set(String::new());
            Ok("Incident noté.".to_string())
        });
    });
    view! {
        <fieldset>
            <legend>"Noter un incident (sans nom d'élève)"</legend>
            <ChampTexte id=format!("tr-inc-jour-{ligne}") libelle="Jour" valeur=jour genre="date"/>
            <Selection id=format!("tr-inc-nature-{ligne}") libelle="Nature" valeur=nature
                options={NATURES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <ZoneTexte id=format!("tr-inc-desc-{ligne}") libelle="Ce qui s'est passé" valeur=description/>
            <Bouton variante=Variante::Secondaire on_click=noter>"Noter l'incident"</Bouton>
        </fieldset>
    }
}

#[component]
fn Exercice(ligne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let eleves = RwSignal::new(String::new());
    let duree = RwSignal::new(String::new());
    let observations = RwSignal::new(String::new());
    let tracer = Callback::new(move |_| {
        let (Some(jour), Ok(eleves_n)) = (
            date(&jour.get_untracked()),
            eleves.get_untracked().trim().parse::<i32>(),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le jour et le nombre d'élèves.".into()));
            return;
        };
        let duree_secondes = match duree.get_untracked().trim() {
            "" => None,
            t => match t.parse::<i32>() {
                Ok(d) => Some(d),
                Err(_) => {
                    ecriture
                        .erreur
                        .set(Some("La durée est un nombre de secondes.".into()));
                    return;
                }
            },
        };
        let b = ExerciceCarBody {
            jour,
            eleves: eleves_n,
            duree_secondes,
            observations: observations.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .transports_tracer_exercice(ligne, &b)
                .await?;
            observations.set(String::new());
            Ok("Exercice tracé.".to_string())
        });
    });
    view! {
        <fieldset>
            <legend>"Tracer un exercice d'évacuation"</legend>
            <ChampTexte id=format!("tr-exo-jour-{ligne}") libelle="Jour" valeur=jour genre="date"/>
            <ChampTexte id=format!("tr-exo-eleves-{ligne}") libelle="Élèves présents" valeur=eleves genre="number"/>
            <ChampTexte id=format!("tr-exo-duree-{ligne}") libelle="Durée d'évacuation (secondes)" valeur=duree genre="number"/>
            <ZoneTexte id=format!("tr-exo-obs-{ligne}") libelle="Observations" valeur=observations/>
            <Bouton variante=Variante::Secondaire on_click=tracer>"Tracer l'exercice"</Bouton>
        </fieldset>
    }
}

/// Comptes qui republient ou sollicitent beaucoup : rien n'est bloqué, la personne décide.
#[component]
pub(super) fn CovoiturageARegarder() -> impl IntoView {
    let comptes = LocalResource::new(|| async {
        session::client()
            .transports_covoiturage_a_regarder()
            .await
            .unwrap_or_default()
    });
    view! {
        {move || comptes.get().filter(|l| !l.is_empty()).map(|l| view! {
            <section class="per-section" aria-labelledby="tr-covoit">
                <h2 id="tr-covoit" class="vs-section-titre">"Covoiturage : comptes à regarder"</h2>
                <p>"Annonces republiées ou nombreuses demandes de contact sur trente jours."</p>
                <ul class="per-liste">
                    {l.into_iter().map(|c| view! {
                        <li>{format!("{} : {} annonce(s), {} demande(s)", c.nom, c.annonces, c.demandes)}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}
