//! Covoiturage entre familles (socle 43, PS10) : `/web/covoiturage`. Aucune adresse, aucun nom d'élève ; les noms des
//! familles n'apparaissent qu'après accord. Le serveur applique ces règles ; l'écran les explique.

use ent_types::periscolaire_services::{AnnonceCovoitBody, AnnonceCovoitDto, ContactCovoitDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::libelle_jours;
use super::options;
use super::services::{cases_jours, lire_jours, ChoixJours};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const ROLES: [(&str, &str); 2] = [
    ("propose", "Je propose des places"),
    ("cherche", "Je cherche une place"),
];
const SENS: [(&str, &str); 3] = [
    ("aller_retour", "Aller et retour"),
    ("aller", "Aller"),
    ("retour", "Retour"),
];

fn resume(role: &str, sens: &str, jours: &[i16], places: i16) -> String {
    format!(
        "{} · {} · {} · {places} place(s)",
        libelle(&ROLES, role),
        libelle(&SENS, sens),
        libelle_jours(jours)
    )
}

fn libelle(table: &[(&'static str, &'static str)], code: &str) -> &'static str {
    table
        .iter()
        .find(|x| x.0 == code)
        .map(|x| x.1)
        .unwrap_or("")
}

#[component]
pub fn PageCovoiturage() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().covoiturage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Covoiturage"/>
        <EnTetePage
            titre="Covoiturage entre familles".to_string()
            sous_titre="Votre quartier ou commune suffit. Votre nom n'est communiqué qu'après accord.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let publiee = d.mon_annonce.is_some();
                view! {
                    <MonAnnonce annonce=d.mon_annonce ecriture=ecriture/>
                    {(!d.contacts.is_empty()).then(|| view! { <Contacts contacts=d.contacts ecriture=ecriture/> })}
                    {publiee.then(|| view! { <Annonces annonces=d.annonces ecriture=ecriture/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn MonAnnonce(annonce: Option<AnnonceCovoitDto>, ecriture: Ecriture) -> impl IntoView {
    let existante = annonce.is_some();
    let role = RwSignal::new(
        annonce
            .as_ref()
            .map(|a| a.role.clone())
            .unwrap_or_else(|| "cherche".into()),
    );
    let sens = RwSignal::new(
        annonce
            .as_ref()
            .map(|a| a.sens.clone())
            .unwrap_or_else(|| "aller_retour".into()),
    );
    let zone = RwSignal::new(annonce.as_ref().map(|a| a.zone.clone()).unwrap_or_default());
    let places = RwSignal::new(
        annonce
            .as_ref()
            .map(|a| a.places.to_string())
            .unwrap_or_else(|| "1".into()),
    );
    let consentement = RwSignal::new(existante);
    let jours = cases_jours();
    if let Some(a) = &annonce {
        for (j, c) in (1..=7).zip(jours) {
            c.set(a.jours.contains(&j));
        }
    }
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = AnnonceCovoitBody {
            role: role.get_untracked(),
            sens: sens.get_untracked(),
            jours: lire_jours(&jours),
            zone: zone.get_untracked(),
            places: places.get_untracked().trim().parse().unwrap_or(0),
            consentement: consentement.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().covoiturage_publier(&b).await?;
            Ok("Annonce enregistrée.".to_string())
        });
    };
    view! {
        <section class="per-section" aria-labelledby="cov-mienne">
            <h2 id="cov-mienne" class="vs-section-titre">"Mon annonce"</h2>
            <form class="per-formulaire" on:submit=envoyer novalidate>
                <Selection id="cov-role" libelle="Je…" valeur=role options=options(&ROLES)/>
                <Selection id="cov-sens" libelle="Trajet" valeur=sens options=options(&SENS)/>
                <ChoixJours prefixe="cov" cases=jours/>
                <ChampTexte id="cov-zone" libelle="Quartier ou commune (jamais d'adresse)" valeur=zone requis=true/>
                <ChampTexte id="cov-places" libelle="Nombre de places" valeur=places genre="number"/>
                <Case id="cov-accord" libelle="J'accepte que les familles participantes voient cette annonce, sans mon nom" coche=consentement/>
                <div><Bouton soumettre=true en_cours=ecriture.en_cours>{if existante { "Mettre à jour" } else { "Publier" }}</Bouton></div>
            </form>
            {existante.then(|| view! {
                <Bouton
                    variante=Variante::Secondaire
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().covoiturage_retirer().await?;
                            Ok("Annonce retirée.".to_string())
                        });
                    })
                >
                    "Retirer mon annonce"
                </Bouton>
            })}
        </section>
    }
}

#[component]
fn Contacts(contacts: Vec<ContactCovoitDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <section class="per-section" aria-labelledby="cov-contacts">
            <h2 id="cov-contacts" class="vs-section-titre">"Mes mises en relation"</h2>
            <ul class="per-liste">
                {contacts.into_iter().map(|c| {
                    let id = c.id;
                    let a_repondre = c.recue && c.etat == "demande";
                    let (libelle, ton) = match c.etat.as_str() {
                        "accepte" => ("Accord", TonEtat::Ok),
                        "refuse" => ("Refusée", TonEtat::Neutre),
                        _ => ("En attente", TonEtat::Info),
                    };
                    let titre = format!("{} · {}", if c.recue { "Demande reçue" } else { "Demande envoyée" }, c.zone);
                    let repondre = move |accepter: bool| {
                        ecriture.lancer(async move {
                            session::client().covoiturage_repondre(id, accepter).await?;
                            Ok("Réponse enregistrée.".to_string())
                        });
                    };
                    view! {
                        <li class="per-carte">
                            <div class="per-carte__tete"><strong>{titre}</strong><Badge libelle=libelle.to_string() ton=ton/></div>
                            <p class="texte-attenue">{libelle_jours(&c.jours)}</p>
                            {c.nom.zip(c.courriel).map(|(n, m)| view! { <p>{format!("{n} · {m}")}</p> })}
                            {a_repondre.then(|| view! {
                                <div class="per-carte__actions">
                                    <Bouton on_click=Callback::new(move |_| repondre(true))>"Accepter et partager mon contact"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| repondre(false))>"Refuser"</Bouton>
                                </div>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Annonces(annonces: Vec<AnnonceCovoitDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <section class="per-section" aria-labelledby="cov-annonces">
            <h2 id="cov-annonces" class="vs-section-titre">"Annonces des autres familles"</h2>
            {if annonces.is_empty() {
                view! { <EtatVide titre="Aucune annonce" message="Aucune autre famille n'a publié d'annonce pour le moment."/> }.into_any()
            } else {
                view! {
                    <ul class="per-liste">
                        {annonces.into_iter().map(|a| {
                            let id = a.id;
                            let zone = a.zone.clone();
                            view! {
                                <li class="per-carte">
                                    <div class="per-carte__tete"><strong>{a.zone}</strong></div>
                                    <p>{resume(&a.role, &a.sens, &a.jours, a.places)}</p>
                                    {match a.ma_demande {
                                        Some(_) => view! { <p class="texte-attenue">"Demande déjà envoyée."</p> }.into_any(),
                                        None => view! {
                                            <Bouton
                                                variante=Variante::Secondaire
                                                libelle_accessible=format!("Demander à être mis en relation : {zone}")
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().covoiturage_demander(id).await?;
                                                        Ok("Demande envoyée.".to_string())
                                                    });
                                                })
                                            >
                                                "Demander à être mis en relation"
                                            </Bouton>
                                        }.into_any(),
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}
