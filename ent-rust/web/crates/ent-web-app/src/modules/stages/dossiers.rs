//! Dossiers de stage (STG-161, STG-162, STG-178) : la liste de travail du secrétariat et de la direction, par
//! période et par état, et la création d'un dossier (élève + période). Le dispositif découle de la période ; le
//! reste (organisme, dates, horaires…) se complète dans la fiche du dossier. Le serveur juge des droits, des
//! chevauchements et de l'activation du dispositif.

use ent_types::stages::{FiltrePeriodesStage, FiltreStagesDossiers, StageListeDto, ETATS_STAGE};
use ent_web_ui::{Badge, Bouton, Dialogue, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::options;
use super::modele_dossier::{corps_creer_dossier, libelle_etat_stage, ton_etat_stage};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

pub fn lien_dossier(id: Uuid) -> String {
    format!("/web/stages/dossiers/{id}")
}

pub fn ton(code: &str) -> TonEtat {
    match ton_etat_stage(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "alerte" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn dates(l: &StageListeDto) -> String {
    match (l.du, l.au) {
        (Some(d), Some(a)) => format!("du {} au {}", date_longue(d), date_longue(a)),
        _ => "dates à fixer".to_string(),
    }
}

#[component]
pub fn SectionDossiers() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let etat = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let periodes = LocalResource::new(|| async {
        session::client()
            .stages_periodes(&FiltrePeriodesStage::default())
            .await
    });
    let dossiers = LocalResource::new(move || {
        let _ = version.get();
        let f = FiltreStagesDossiers {
            periode_id: Uuid::parse_str(&periode.get()).ok(),
            eleve_id: None,
            etat: Some(etat.get()).filter(|e| !e.is_empty()),
        };
        async move { session::client().stages_dossiers(&f).await }
    });
    let peut_preparer = move || moteur.get().a("stages.preparer");
    let ouvert = RwSignal::new(false);
    let mut options_etat = vec![(String::new(), "Tous".to_string())];
    options_etat.extend(options(&ETATS_STAGE));
    view! {
        <h2 class="stg-titre-section">"Dossiers de stage"</h2>
        <RetourEcriture ecriture=ecriture/>
        <div class="stg-ligne">
            {move || match periodes.get() {
                Some(Ok(l)) => {
                    let mut opts = vec![(String::new(), "Toutes les périodes".to_string())];
                    opts.extend(l.iter().map(|p| (p.id.to_string(), p.libelle.clone())));
                    view! { <Selection id="stg-d-periode" libelle="Période".to_string() valeur=periode options=opts/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            }}
            <Selection id="stg-d-etat" libelle="État".to_string() valeur=etat options=options_etat/>
        </div>
        {move || peut_preparer().then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Ouvrir un dossier de stage"</Bouton>
            </div>
        })}
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des dossiers…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun dossier" message="Aucun dossier de stage ne correspond à ce filtre."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|d| {
                        let resume = dates(&d);
                        view! {
                            <li class="stg-carte">
                                <p>
                                    <strong><a href=lien_dossier(d.id)>{format!("{} {}", d.eleve_prenom, d.eleve_nom)}</a></strong>" "
                                    <Badge libelle=libelle_etat_stage(&d.etat) ton=ton(&d.etat)/>
                                </p>
                                <p>{format!("{}{}", d.classe.clone().map(|c| format!("{c} · ")).unwrap_or_default(), resume)}</p>
                                <p class="texte-attenue">{d.organisme.clone().unwrap_or_else(|| "Lieu de stage à trouver".to_string())}</p>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || peut_preparer().then(|| view! { <FormulaireOuvrir ouvert=ouvert periodes=periodes ecriture=ecriture/> })}
    }
}

#[component]
fn FormulaireOuvrir(
    ouvert: RwSignal<bool>,
    periodes: LocalResource<Result<Vec<ent_types::stages::PeriodeStageDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let periode = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let ouvrir = move |_| match corps_creer_dossier(eleve.get().map(|(i, _)| i), &periode.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_creer_dossier(&corps)
                    .await
                    .map(|d| format!("Dossier de {} {} ouvert.", d.eleve_prenom, d.eleve_nom))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <Dialogue ouvert=ouvert titre="Ouvrir un dossier de stage".to_string() id="stg-ouvrir".to_string()>
            <p>"Seules les périodes publiées peuvent recevoir un dossier. Le dispositif est celui de la période."</p>
            {move || match periodes.get() {
                Some(Ok(l)) => {
                    let mut opts = vec![(String::new(), "Choisir la période…".to_string())];
                    opts.extend(l.iter().filter(|p| p.etat == "publiee").map(|p| (p.id.to_string(), p.libelle.clone())));
                    view! { <Selection id="stg-o-periode" libelle="Période".to_string() valeur=periode options=opts requis=true/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            }}
            {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève choisi : {nom}")}</p> })}
            <RechercheEleve id="stg-o-eleve".to_string() libelle="Élève".to_string()
                action="Choisir l'élève".to_string()
                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom))))/>
            <super::ErreurSaisie ecriture=ecriture/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir le dossier"</Bouton>
            </div>
        </Dialogue>
    }
}
