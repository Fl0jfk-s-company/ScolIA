//! Programmation annuelle des sorties et voyages (lot V10a) : projets de l'année, proposition, validation ou refus par
//! la direction, indicateurs de pilotage. L'écran n'ajoute aucune règle (droits, états, vote du conseil : serveur).

use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::budget::modele::euros;
use super::modele::{libelle_destination, DESTINATIONS};
use super::modele_programmation::{
    composer_decision, composer_projet, en_attente, libelle_etat, ligne, resume_indicateurs,
    retirable, FORMES,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

#[component]
pub fn PageProgrammation() -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(|| async { session::client().voyage_programmation().await });
    let indicateurs = LocalResource::new(|| async { session::client().voyage_indicateurs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        indicateurs.refetch();
    }));
    view! {
        <Title text="Programmation annuelle"/>
        <EnTetePage
            surtitre="Sorties et voyages".to_string()
            titre="Programmation annuelle".to_string()
            sous_titre="Les projets de l'année, leur validation et les indicateurs de pilotage.".to_string()
        />
        <LienBouton href=navigation::VOYAGES.to_string() variante=Variante::Secondaire>"Retour aux sorties"</LienBouton>
        {move || match indicateurs.get() {
            Some(Ok(i)) => view! {
                <section aria-label="Indicateurs" class="voy-tableau">
                    {resume_indicateurs(&i).into_iter().map(|t| view! { <p>{t}</p> }).collect_view()}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
        {move || moteur.get().a("voyages.creer").then(|| view! { <Proposer ecriture=ecriture/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des projets…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.projets.is_empty() => view! {
                <EtatVide titre="Aucun projet" message="Aucun projet n'est programmé pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let valider = moteur.get().a("voyages.valider");
                view! {
                    <p role="status">{format!("Budget des projets validés : {}", euros(l.budget_valide_centimes))}</p>
                    <ul class="voy-liste voy-liste--simple">
                        {l.projets.iter().map(|p| {
                            let (id, version) = (p.id, p.version);
                            let texte = ligne(p, libelle_destination(&p.destination));
                            let (attente, retire) = (en_attente(p), retirable(p));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {(attente && valider).then(|| view! { <Decider id=id version=version ecriture=ecriture/> })}
                                    {(retire && valider).then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().voyage_programmation_retirer(id).await?;
                                                Ok(format!("Projet {}.", libelle_etat("retiree").to_lowercase()))
                                            })
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Proposer(ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let forme = RwSignal::new("sans_nuitee".to_string());
    let destination = RwSignal::new("proximite".to_string());
    let effectif = RwSignal::new(String::new());
    let budget = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let formes: Vec<(String, String)> = FORMES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let destinations: Vec<(String, String)> = DESTINATIONS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section aria-labelledby="voy-prog-proposer">
            <h2 id="voy-prog-proposer" class="vs-section-titre">"Proposer un projet"</h2>
            <ChampTexte id="voy-prog-titre" libelle="Titre du projet" valeur=titre/>
            <Selection id="voy-prog-forme" libelle="Forme" valeur=forme options=formes/>
            <Selection id="voy-prog-destination" libelle="Destination" valeur=destination options=destinations/>
            <ChampTexte id="voy-prog-effectif" libelle="Effectif prévu" valeur=effectif genre="number"/>
            <ChampTexte id="voy-prog-budget" libelle="Budget prévisionnel global (€)" valeur=budget aide="Par exemple 12500,50."/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_projet(&titre.get_untracked(), &forme.get_untracked(), &destination.get_untracked(), &effectif.get_untracked(), &budget.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(saisie) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().voyage_programmation_proposer(&saisie).await?;
                                Ok("Projet proposé à la direction.".to_string())
                            })
                        }
                    }
                })>"Proposer le projet"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Decider(id: Uuid, version: i32, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |decision: &'static str, message: &'static str| {
        Callback::new(move |_| {
            match composer_decision(
                decision,
                &motif.get_untracked(),
                &date.get_untracked(),
                &reference.get_untracked(),
                version,
            ) {
                Err(m) => erreur.set(Some(m)),
                Ok(saisie) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client()
                            .voyage_programmation_decider(id, &saisie)
                            .await?;
                        Ok(message.to_string())
                    })
                }
            }
        })
    };
    view! {
        <details>
            <summary>"Décider"</summary>
            <ChampTexte id=format!("voy-prog-motif-{id}") libelle="Motif (obligatoire pour un refus)" valeur=motif/>
            <ChampTexte id=format!("voy-prog-date-{id}") libelle="Date de la délibération du conseil (public)" valeur=date genre="date"/>
            <ChampTexte id=format!("voy-prog-ref-{id}") libelle="Référence de la délibération" valeur=reference/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=envoyer("valider", "Projet validé.")>"Valider"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer("refuser", "Projet refusé.")>"Refuser"</Bouton>
        </details>
    }
}
