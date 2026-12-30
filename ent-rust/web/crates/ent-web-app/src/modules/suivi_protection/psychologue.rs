//! Socle 36, lot SO5 : psychologue, coordination (niveau 1). `/web/suivi/psy` : entretiens (jour, durée, nature neutre, **aucune
//! note**), suivis ouverts et clos. `/web/suivi/communications` : ce que le psychologue a écrit à un titulaire, dans l'ENT.
//! Le serveur décide (droit `suivi.psy.saisir`, attestation du DPO) ; un refus s'affiche tel quel.

use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{controle_duree_entretien, libelle_nature_entretien, options_nature_entretien};
use super::GardePersonnel;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

#[component]
pub fn PagePsychologue() -> impl IntoView {
    view! {
        <Title text="Psychologue : entretiens et suivis"/>
        <GardePersonnel titre="Entretiens et suivis" sous_titre="Date, durée et nature neutre : aucune note clinique ici.">
            <ContenuPsychologue/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuPsychologue() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let entretiens = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_psy_entretiens().await }
    });
    let suivis = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_psy_suivis().await }
    });
    let eleve = RwSignal::new(None::<(uuid::Uuid, String)>);
    let nature = RwSignal::new("individuel".to_string());
    let duree = RwSignal::new("30".to_string());
    let erreur = RwSignal::new(None::<String>);
    let a_suivre = RwSignal::new(None::<(uuid::Uuid, String)>);
    let accord = RwSignal::new("non".to_string());
    let ouvrir_suivi = move |_| {
        let Some((id, _)) = a_suivre.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let pastille = accord.get_untracked() == "oui";
        a_suivre.set(None);
        ecriture.lancer(async move {
            session::client()
                .suivi_psy_ouvrir(id, pastille)
                .await
                .map(|_| "Suivi ouvert.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <super::complements::NotesHeritees ecriture=ecriture version=version/>
        <section aria-labelledby="psy-entretien-titre">
            <h2 id="psy-entretien-titre">"Enregistrer un entretien"</h2>
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let Some((id, _)) = eleve.get_untracked() else {
                    erreur.set(Some("Choisissez l'élève.".to_string()));
                    return;
                };
                match controle_duree_entretien(&duree.get_untracked()) {
                    Ok(d) => {
                        erreur.set(None);
                        let n = nature.get_untracked();
                        eleve.set(None);
                        ecriture.lancer(async move {
                            session::client().suivi_psy_entretien(id, aujourdhui(), d, &n).await
                                .map(|_| "Entretien enregistré.".to_string())
                        });
                    }
                    Err(m) => erreur.set(Some(m)),
                }
            }>
                {move || match eleve.get() {
                    Some((_, nom)) => view! { <p>{format!("Élève : {nom}")}</p> }.into_any(),
                    None => view! {
                        <RechercheEleve id="psy-eleve" libelle="Élève" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <Selection id="psy-nature" libelle="Nature" valeur=nature options=options_nature_entretien() requis=true/>
                <ChampTexte id="psy-duree" libelle="Durée (minutes)" valeur=duree genre="number" requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
        </section>
        <section aria-labelledby="psy-suivis-titre">
            <h2 id="psy-suivis-titre">"Mes suivis"</h2>
            <details>
                <summary>"Ouvrir un suivi"</summary>
                {move || match a_suivre.get() {
                    Some((_, nom)) => view! { <p>{format!("Élève : {nom}")}</p> }.into_any(),
                    None => view! {
                        <RechercheEleve id="psy-suivi-eleve" libelle="Élève" on_choisir=Callback::new(move |(id, nom)| a_suivre.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <Selection id="psy-suivi-accord" libelle="L'élève accepte que le professeur principal sache qu'un suivi existe (sans détail)"
                    valeur=accord options=vec![("non".to_string(), "Non".to_string()), ("oui".to_string(), "Oui".to_string())]/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir_suivi)>"Ouvrir le suivi"</Bouton>
            </details>
            {move || match suivis.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivis.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun suivi" message="Aucun suivi n'est ouvert."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|s| {
                        let id = s.id;
                        let clos = s.clos_le.is_some();
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("Ouvert le {}", date_heure_paris(s.ouvert_le))}</p>
                                {if clos {
                                    view! { <Badge libelle="Clos" ton=TonEtat::Neutre/> }.into_any()
                                } else {
                                    view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().suivi_psy_clore(id).await.map(|()| "Suivi clos.".to_string())
                                            });
                                        })>"Clore le suivi"</Bouton>
                                    }.into_any()
                                }}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        <super::accords_psy::AccordsPsy/>
        <section aria-labelledby="psy-liste-titre">
            <h2 id="psy-liste-titre">"Mes derniers entretiens"</h2>
            {move || match entretiens.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| entretiens.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun entretien" message="Aucun entretien enregistré."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|e| view! {
                        <li>{format!("{} : {} ({} min)", date_longue(e.le), libelle_nature_entretien(&e.nature), e.duree_minutes)}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Ce que le psychologue a écrit au titulaire connecté, dans l'ENT (jamais par courriel).
#[component]
pub fn PageCommunications() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().suivi_communications_recues().await });
    view! {
        <Title text="Messages du psychologue"/>
        <EnTetePage titre="Messages du psychologue".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun message" message="Le psychologue ne vous a rien adressé."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|c| view! {
                    <li class="jvs-ligne">
                        <p>{format!("Reçu le {}", date_heure_paris(c.envoye_le))}</p>
                        <p>{c.texte}</p>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}
