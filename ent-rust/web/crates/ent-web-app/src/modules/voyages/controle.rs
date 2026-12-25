//! Autorités de contrôle d'un voyage : délibération du conseil d'administration (établissement public, voyage avec
//! nuitées) et déclaration Ariane (voyage à l'étranger). L'écran n'ajoute aucune règle (droits, circuit, garde
//! « prête » : serveur).

use ent_types::voyages::SortieDetailDto;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele_controle::{
    composer_ariane, composer_deliberation, ligne_ariane, ligne_deliberation, DECISIONS,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Controle(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let suivi = d.acces.porteur || d.acces.valider || d.acces.autoriser;
    suivi.then(|| {
        let voyage = d.sortie.forme == "voyage";
        let etranger = d.sortie.destination == "etranger";
        view! {
            {voyage.then(|| view! { <Deliberation d=d.clone() ecriture=ecriture/> })}
            {etranger.then(|| view! { <Ariane d=d.clone() ecriture=ecriture/> })}
        }
    })
}

#[component]
fn Deliberation(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let etat =
        LocalResource::new(move || async move { session::client().voyage_deliberation(id).await });
    let peut = d.acces.valider || d.acces.autoriser;
    let decision = RwSignal::new("favorable".to_string());
    let le = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let transmise = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = DECISIONS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        {move || match etat.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de la délibération…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(e)) if !e.circuit_public => ().into_any(),
            Some(Ok(e)) => view! {
                <section aria-labelledby="voy-delib">
                    <h2 id="voy-delib" class="vs-section-titre">"Délibération du conseil d'administration"</h2>
                    {if e.executoire {
                        view! { <Alerte niveau=Niveau::Info titre="Délibération favorable et exécutoire.".to_string()/> }.into_any()
                    } else {
                        view! { <Alerte niveau=Niveau::Avertissement titre="Pas de délibération favorable exécutoire : le voyage ne peut pas être autorisé.".to_string()/> }.into_any()
                    }}
                    <ul class="voy-liste voy-liste--simple">
                        {e.historique.iter().map(|l| view! { <li class="voy-ligne">{ligne_deliberation(l)}</li> }).collect_view()}
                    </ul>
                    {peut.then(|| view! {
                        <Selection id="voy-delib-decision" libelle="Décision du conseil" valeur=decision options=options.clone()/>
                        <ChampTexte id="voy-delib-date" libelle="Date de la délibération" valeur=le genre="date"/>
                        <ChampTexte id="voy-delib-ref" libelle="Référence" valeur=reference/>
                        <ChampTexte id="voy-delib-transmise" libelle="Date de transmission à l'autorité de contrôle" valeur=transmise genre="date"/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            match composer_deliberation(&decision.get_untracked(), &le.get_untracked(), &reference.get_untracked(), &transmise.get_untracked()) {
                                Err(m) => erreur.set(Some(m)),
                                Ok(saisie) => {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().voyage_deliberation_enregistrer(id, &saisie).await?;
                                        etat.refetch();
                                        Ok("Délibération enregistrée.".to_string())
                                    })
                                }
                            }
                        })>"Enregistrer la délibération"</Bouton>
                    })}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Ariane(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let etat = LocalResource::new(move || async move { session::client().voyage_ariane(id).await });
    let le = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || match etat.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de la déclaration Ariane…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(e)) => {
                let declaree = e.declaree;
                view! {
                    <section aria-labelledby="voy-ariane">
                        <h2 id="voy-ariane" class="vs-section-titre">"Déclaration Ariane"</h2>
                        {if declaree {
                            view! { <Alerte niveau=Niveau::Info titre="Déclaration faite.".to_string()/> }.into_any()
                        } else {
                            view! { <Alerte niveau=Niveau::Avertissement titre="Déclaration à faire avant que la sortie soit prête.".to_string()/> }.into_any()
                        }}
                        <ul class="voy-liste voy-liste--simple">
                            {e.historique.iter().map(|l| view! { <li class="voy-ligne">{ligne_ariane(l)}</li> }).collect_view()}
                        </ul>
                        {(!declaree).then(|| view! {
                            <ChampTexte id="voy-ariane-date" libelle="Date de la déclaration" valeur=le genre="date"/>
                            <ChampTexte id="voy-ariane-ref" libelle="Référence ou justificatif" valeur=reference/>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                match composer_ariane(&le.get_untracked(), &reference.get_untracked()) {
                                    Err(m) => erreur.set(Some(m)),
                                    Ok(saisie) => {
                                        erreur.set(None);
                                        ecriture.lancer(async move {
                                            session::client().voyage_ariane_declarer(id, &saisie).await?;
                                            etat.refetch();
                                            Ok("Déclaration Ariane enregistrée.".to_string())
                                        })
                                    }
                                }
                            })>"Enregistrer la déclaration"</Bouton>
                        })}
                        {declaree.then(|| view! {
                            <ChampTexte id="voy-ariane-motif" libelle="Motif du retrait" valeur=motif/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let m = motif.get_untracked();
                                if m.trim().is_empty() {
                                    erreur.set(Some("Indiquez le motif du retrait.".into()));
                                } else {
                                    erreur.set(None);
                                    ecriture.lancer(async move {
                                        session::client().voyage_ariane_retirer(id, m.trim()).await?;
                                        etat.refetch();
                                        Ok("Déclaration retirée.".to_string())
                                    })
                                }
                            })>"Retirer la déclaration"</Bouton>
                        })}
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    </section>
                }.into_any()
            }
        }}
    }
}
