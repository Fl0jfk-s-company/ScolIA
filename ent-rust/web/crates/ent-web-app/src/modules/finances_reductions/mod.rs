//! **Réductions** (socle 24, lot F8) : fratrie, personnel et réductions nominatives de l'année, `/web/comptabilite/reductions`.
//! Routes d'`ent-api` : `/finances/reductions` (lecture `facturation.lire`, création `facturation.tarifs`) et
//! `/finances/reductions/{id}/eleves`. Le serveur décide des droits et des taux ; l'écran propose et affiche le refus.
//! Logique pure : `modele.rs`.

pub mod modele;

use chrono::Datelike;
use ent_web_api::types_finances::ReductionDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::finances::modele::annee_valide;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{composer_reduction, phrase_reduction, NATURES};

pub const ADRESSE_REDUCTIONS: &str = "/web/comptabilite/reductions";

/// L'année scolaire qui court : de septembre à août (`2026-2027` à partir d'août 2026).
fn annee_par_defaut() -> String {
    let j = aujourdhui();
    let debut = if j.month() >= 8 {
        j.year()
    } else {
        j.year() - 1
    };
    format!("{debut}-{}", debut + 1)
}

#[component]
pub fn PageReductions() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Réductions"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Réductions".to_string()
            sous_titre="Fratrie, personnel et réductions accordées élève par élève : le taux s'applique aux frais de scolarité à la génération des factures.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let annee = RwSignal::new(annee_par_defaut());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move {
            if annee_valide(&a) {
                session::client()
                    .reductions_finances(a.trim())
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <ChampTexte id="red-annee" libelle="Année scolaire" valeur=annee aide="AAAA-AAAA"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des réductions…"/> }.into_any(),
            Some(Ok(None)) => view! { <Alerte niveau=Niveau::Info titre="Saisissez l'année au format 2026-2027."/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Les réductions sont lues par la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucune réduction" message="Aucune réduction n'est définie pour cette année : créez-la ci-dessous."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="pile">
                    {l.into_iter().map(|r| view! { <LigneReduction reduction=r ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <NouvelleReduction annee=annee ecriture=ecriture/>
    }
}

#[component]
fn LigneReduction(reduction: ReductionDto, ecriture: Ecriture) -> impl IntoView {
    let id = reduction.id;
    let nominative = reduction.nature != "fratrie";
    let phrase = phrase_reduction(&reduction);
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <li class="voy-ligne">
            <span>{phrase}" — "{reduction.libelle.clone()}</span>
            {nominative.then(|| view! {
                <details>
                    <summary>"Accorder à un élève"</summary>
                    <RechercheEleve
                        id=format!("red-eleve-{id}")
                        libelle="Rechercher l'élève"
                        on_choisir=Callback::new(move |e: (Uuid, String)| choisi.set(Some(e)))
                    />
                    {move || choisi.get().map(|(eid, nom)| view! {
                        <p>"Élève choisi : "{nom.clone()}</p>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().accorder_reduction(id, eid).await?;
                                Ok("Réduction accordée.".to_string())
                            })
                        })>"Accorder la réduction"</Bouton>
                    })}
                </details>
            })}
        </li>
    }
}

#[component]
fn NouvelleReduction(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("fratrie".to_string());
    let rang = RwSignal::new("3".to_string());
    let taux = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        match composer_reduction(
            &annee.get_untracked(),
            &code.get_untracked(),
            &libelle.get_untracked(),
            &nature.get_untracked(),
            &rang.get_untracked(),
            &taux.get_untracked(),
        ) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(b) => ecriture.lancer(async move {
                session::client().creer_reduction(&b).await?;
                Ok("Réduction créée.".to_string())
            }),
        }
    });
    view! {
        <details class="pile">
            <summary>"Créer une réduction"</summary>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer.run(()); }>
                <ChampTexte id="red-code" libelle="Code" valeur=code requis=true/>
                <ChampTexte id="red-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <Selection id="red-nature" libelle="Nature" valeur=nature
                    options=NATURES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <Show when=move || nature.get() == "fratrie">
                    <ChampTexte id="red-rang" libelle="À partir du enfant n° (2 à 20)" valeur=rang inputmode="numeric"/>
                </Show>
                <ChampTexte id="red-taux" libelle="Taux (%)" valeur=taux inputmode="decimal" requis=true/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer"</Bouton>
            </form>
        </details>
    }
}
