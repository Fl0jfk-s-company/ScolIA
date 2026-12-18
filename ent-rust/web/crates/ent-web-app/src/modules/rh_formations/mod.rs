//! Plan de formation (socle 49, lot RH8) : `/web/rh/formations`. Demandes, décision, inscription, attestation, annulation et
//! budget accepté de l'année. Les personnes se choisissent et s'affichent **par leur nom** (rendu par le serveur sous le droit
//! `rh.formation.gerer`) ; aucun identifiant n'est affiché. Le serveur reste l'autorité.

pub mod modele;

use std::collections::HashMap;

use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    annee_du_plan, composer_demande, libelle_etat, libelle_opco, peut_annuler, peut_attester,
    peut_decider, peut_inscrire, phrase_formation, phrase_plan, ton_etat,
};

#[component]
pub fn PageFormations() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Plan de formation"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Plan de formation".to_string()
            sous_titre="Les demandes de formation de l'année, leur décision, les inscriptions et les attestations.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_formations_rh() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui gère le plan de formation."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let annee = RwSignal::new(annee_du_plan(aujourdhui()));
    let motif = RwSignal::new(String::new());
    let session_du = RwSignal::new(String::new());
    let session_au = RwSignal::new(String::new());
    let noms = LocalResource::new(|| async { session::client().rh_salaries_noms().await });
    let plan = LocalResource::new(move || {
        let (_, a) = (version.get(), annee.get());
        async move { session::client().rh_plan_formation(a).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="fo-plan">
            <h2 id="fo-plan" class="vs-section-titre">"Plan de l'année"</h2>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annee.update(|a| *a -= 1))>"Année précédente"</Bouton>
                <strong>{move || annee.get().to_string()}</strong>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annee.update(|a| *a += 1))>"Année suivante"</Bouton>
            </div>
            <div class="rhe-actions">
                <ChampTexte id="fo-motif" libelle="Motif d'un refus (obligatoire pour refuser)" valeur=motif/>
                <ChampTexte id="fo-du" libelle="Inscription : du" genre="date" valeur=session_du/>
                <ChampTexte id="fo-au" libelle="Inscription : au" genre="date" valeur=session_au/>
            </div>
            {move || match (plan.get(), noms.get()) {
                (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement du plan…"/> }.into_any(),
                (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| noms.refetch())/> }.into_any(),
                (Some(Ok(p)), Some(Ok(n))) => {
                    let table: HashMap<Uuid, String> = n.into_iter().map(|x| (x.salarie_id, x.nom)).collect();
                    let resume = phrase_plan(&p);
                    if p.demandes.is_empty() {
                        return view! { <EtatVide titre="Aucune demande" message="Aucune demande de formation n'est enregistrée pour cette année."/> }.into_any();
                    }
                    view! {
                        <p>{resume}</p>
                        <ul class="rhe-liste">
                            {p.demandes.into_iter().map(|f| {
                                let id = f.id;
                                let nom = table.get(&f.salarie_id).cloned().unwrap_or_else(|| "Personne".to_string());
                                let phrase = phrase_formation(&f, &nom);
                                let etat = f.etat.clone();
                                let (d, i, a, x) = (peut_decider(&etat), peut_inscrire(&etat), peut_attester(&etat), peut_annuler(&etat));
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{phrase}</strong>
                                        <Badge libelle=libelle_etat(&etat) ton=ton_etat(&etat)/>
                                        <span class="texte-attenue">{libelle_opco(&f.opco_etat)}</span>
                                        {d.then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_decider_formation(id, true, None).await?;
                                                    Ok("Demande acceptée.".to_string())
                                                });
                                            })>"Accepter"</Bouton>
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let m = motif.get_untracked();
                                                ecriture.lancer(async move {
                                                    let t = m.trim().to_string();
                                                    if t.is_empty() {
                                                        return Err(ApiError::Invalide("Indiquez le motif du refus.".to_string()));
                                                    }
                                                    session::client().rh_decider_formation(id, false, Some(&t)).await?;
                                                    Ok("Demande refusée.".to_string())
                                                });
                                            })>"Refuser"</Bouton>
                                        })}
                                        {i.then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let (du, au) = (session_du.get_untracked(), session_au.get_untracked());
                                                ecriture.lancer(async move {
                                                    let p = |s: &str| chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
                                                        .map_err(|_| ApiError::Invalide("Renseignez les dates de la session.".to_string()));
                                                    session::client().rh_inscrire_formation(id, p(&du)?, p(&au)?).await?;
                                                    Ok("Inscription enregistrée.".to_string())
                                                });
                                            })>"Inscrire"</Bouton>
                                        })}
                                        {a.then(|| view! {
                                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_attester_formation(id, aujourdhui()).await?;
                                                    Ok("Formation marquée réalisée à la date du jour.".to_string())
                                                });
                                            })>"Attester la formation"</Bouton>
                                        })}
                                        {x.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_annuler_formation(id).await?;
                                                    Ok("Demande annulée.".to_string())
                                                });
                                            })>"Annuler"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        {move || match noms.get() {
            Some(Ok(n)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(n.into_iter().map(|x| (x.salarie_id.to_string(), x.nom)));
                view! { <Demande ecriture=ecriture annee=annee personnes=options/> }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Demande(
    ecriture: Ecriture,
    annee: RwSignal<i32>,
    personnes: Vec<(String, String)>,
) -> impl IntoView {
    let salarie = RwSignal::new(String::new());
    let intitule = RwSignal::new(String::new());
    let organisme = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let cout = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_demande(
            &salarie.get_untracked(),
            &intitule.get_untracked(),
            &organisme.get_untracked(),
            &heures.get_untracked(),
            &cout.get_untracked(),
        );
        let a = annee.get_untracked();
        ecriture.lancer(async move {
            let (s, i, o, h, c) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_demander_formation(s, &i, o.as_deref(), h, c, a)
                .await?;
            intitule.set(String::new());
            organisme.set(String::new());
            heures.set(String::new());
            cout.set(String::new());
            Ok("Demande de formation enregistrée.".to_string())
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="fo-demande">
            <h2 id="fo-demande" class="vs-section-titre">"Enregistrer une demande de formation"</h2>
            <form class="rhe-actions" on:submit=envoyer novalidate=true>
                <Selection id="fo-salarie" libelle="Personne" valeur=salarie options=personnes requis=true/>
                <ChampTexte id="fo-intitule" libelle="Intitulé de la formation" valeur=intitule requis=true/>
                <ChampTexte id="fo-organisme" libelle="Organisme (facultatif)" valeur=organisme/>
                <ChampTexte id="fo-heures" libelle="Heures" valeur=heures requis=true inputmode="numeric"/>
                <ChampTexte id="fo-cout" libelle="Coût en euros (facultatif)" valeur=cout inputmode="decimal"/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer la demande"</Bouton>
            </form>
        </section>
    }
}
