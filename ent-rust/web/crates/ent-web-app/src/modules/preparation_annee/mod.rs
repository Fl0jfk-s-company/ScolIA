//! Préparation de l'année suivante (socle 6, lot P8, PRS-51, PRS-127 à PRS-129) : `/web/personnels/prevision`. La
//! direction recueille les vœux, compare des scénarios, arbitre et publie ; le coordinateur lit les vœux de sa discipline
//! et propose. Le serveur décide de ce que chacun voit ; rien ne change dans la répartition tant que rien n'est retenu.

pub mod modele;
mod scenarios;

use ent_types::personnels_prevision::{CampagneVoeuxDto, OuvrirCampagneBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::REPARTITION_PERSONNEL;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};
use modele::{annees_a_preparer, phrase_publication, phrase_voeu};
use scenarios::Scenarios;

#[component]
pub fn PagePreparationAnnee() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Préparer l'année suivante"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Préparer l'année suivante".to_string()
            sous_titre="Vœux des enseignants, scénarios de répartition, puis publication prévisionnelle.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Annees/> }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let choisie = RwSignal::new(String::new());
    let moteur = use_droits_moteur();
    let direction = Memo::new(move |_| moteur.get().peut_recueillir_voeux());
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options = annees_a_preparer(&l);
                if choisie.with_untracked(String::is_empty) {
                    choisie.set(options.first().map(|o| o.0.clone()).unwrap_or_default());
                }
                view! {
                    <div class="vis-formulaire">
                        <Selection id="pra-annee" libelle="Année à préparer" valeur=choisie options=options/>
                    </div>
                }.into_any()
            }
        }}
        {move || Uuid::parse_str(&choisie.get()).ok().map(|annee| view! {
            <Voeux annee=annee/>
            <Scenarios annee=annee/>
            {move || direction.get().then(|| view! { <Publication annee=annee/> })}
        })}
    }
}

#[component]
fn Voeux(annee: Uuid) -> impl IntoView {
    let voeux = LocalResource::new(move || async move { session::client().voeux(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| voeux.refetch()));
    view! {
        <section class="rva-section" aria-labelledby="pra-voeux">
            <h2 id="pra-voeux" class="vs-section-titre">"Vœux des enseignants"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match voeux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des vœux…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => {
                    view! { <AccesRefuse message="Cette page est réservée à la direction et aux coordinateurs de discipline."/> }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| voeux.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let (sans, campagne) = (v.sans_reponse, v.campagne);
                    let ouverte = campagne.is_some();
                    view! {
                        {campagne.as_ref().map(|c| view! { <p>{phrase_campagne(c)}</p> })}
                        {v.peut_ouvrir.then(|| view! { <Campagne annee=annee campagne=campagne ecriture=ecriture/> })}
                        {(!ouverte).then(|| view! { <EtatVide titre="Pas de campagne" message="Aucune campagne de vœux n'est ouverte pour cette année."/> })}
                        <ul class="rva-lignes">
                            {v.voeux.into_iter().map(|v| view! {
                                <li class="rva-ligne">
                                    <strong>{v.agent.clone()}</strong>
                                    <p>{phrase_voeu(&v)}</p>
                                    {v.commentaire.map(|c| view! { <p class="vis-texte texte-attenue">{c}</p> })}
                                </li>
                            }).collect_view()}
                        </ul>
                        {(!sans.is_empty()).then(|| view! {
                            <details class="vis-ouvrir">
                                <summary>{format!("{} enseignant(s) sans réponse", sans.len())}</summary>
                                <p>{sans.into_iter().map(|a| a.libelle).collect::<Vec<_>>().join(", ")}</p>
                            </details>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

fn phrase_campagne(c: &CampagneVoeuxDto) -> String {
    let etat = match c.ouverte {
        true => "Campagne ouverte",
        false => "Campagne fermée aujourd'hui",
    };
    format!(
        "{etat} : du {} au {}.",
        date_longue(c.ouverte_du),
        date_longue(c.ouverte_au)
    )
}

#[component]
fn Campagne(annee: Uuid, campagne: Option<CampagneVoeuxDto>, ecriture: Ecriture) -> impl IntoView {
    let jour = aujourdhui();
    let (du, au, texte) = match &campagne {
        Some(c) => (
            c.ouverte_du,
            c.ouverte_au,
            c.consigne.clone().unwrap_or_default(),
        ),
        None => (jour, jour + chrono::Duration::days(21), String::new()),
    };
    let du = RwSignal::new(du.to_string());
    let au = RwSignal::new(au.to_string());
    let consigne = RwSignal::new(texte);
    let titre = match campagne {
        Some(_) => "Changer les dates ou la consigne",
        None => "Ouvrir la campagne de vœux",
    };
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let date = |s: RwSignal<String>| {
                chrono::NaiveDate::parse_from_str(&s.get_untracked(), "%Y-%m-%d")
                    .map_err(|_| ApiError::Invalide("indiquez les deux dates".into()))
            };
            let b = OuvrirCampagneBody {
                ouverte_du: date(du)?,
                ouverte_au: date(au)?,
                consigne: Some(consigne.get_untracked()),
            };
            session::client().voeux_campagne(annee, &b).await?;
            Ok(
                "Campagne enregistrée. Les enseignants répondent depuis « Mon service »."
                    .to_string(),
            )
        });
    });
    view! {
        <details class="vis-ouvrir">
            <summary>{titre}</summary>
            <div class="vis-formulaire">
                <ChampTexte id="pra-du" libelle="Ouverte du" valeur=du genre="date" requis=true/>
                <ChampTexte id="pra-au" libelle="Au" valeur=au genre="date" requis=true/>
            </div>
            <ZoneTexte id="pra-consigne" libelle="Consigne aux enseignants (facultatif)" valeur=consigne/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer la campagne"</Bouton>
        </details>
    }
}

#[component]
fn Publication(annee: Uuid) -> impl IntoView {
    let etat = LocalResource::new(move || async move { session::client().prevision(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    let confirmer = RwSignal::new(false);
    let publier = Callback::new(move |_| {
        ecriture.lancer(async move {
            let p = session::client().prevision_publier(annee).await?;
            Ok(format!(
                "Répartition publiée : {} enseignant(s) prévenu(s).",
                p.enseignants
            ))
        });
    });
    view! {
        <section class="rva-section" aria-labelledby="pra-publication">
            <h2 id="pra-publication" class="vs-section-titre">"Publication prévisionnelle"</h2>
            <p class="texte-attenue">"Chaque enseignant voit ses cours à venir, sans élève et sans droit de saisie. Ce que vous changez ensuite lui est signalé."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match etat.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(p)) => {
                    let libelle = match p.publiee_le {
                        Some(_) => "Publier de nouveau",
                        None => "Publier la répartition",
                    };
                    let vide = p.enseignants == 0;
                    view! {
                        <p>{phrase_publication(&p)}</p>
                        <div class="rva-actions">
                            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || vide) en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| confirmer.set(true))>{libelle}</Bouton>
                            <LienBouton href=REPARTITION_PERSONNEL.to_string() variante=Variante::Secondaire>"Reconduire et ouvrir les services"</LienBouton>
                        </div>
                    }.into_any()
                }
            }}
            <ConfirmationDetaillee
                ouvert=confirmer
                id="pra-publier"
                titre="Publier la répartition"
                message=Signal::derive(|| "Prévenir tous les enseignants concernés et leur montrer leurs cours prévisionnels ?".to_string())
                libelle_confirmer="Publier et prévenir"
                on_confirmer=publier
            />
        </section>
    }
}
