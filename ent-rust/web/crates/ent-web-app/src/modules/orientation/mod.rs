//! Orientation (socle 37, lots OR1 et OR2) : plan de l'année, activités, intervenants, `/web/orientation`, paramétrage de l'année (calendrier daté et sourcé, demi-journées, mode
//! « doublon »), types d'activités, référentiel de la fiche Avenir et catalogue des formations cibles. Droits jugés par le serveur
//! (`orientation.plan_gerer`, `orientation.catalogue_gerer`) ; l'écran affiche.

mod activites;
mod calendrier;
mod catalogue;
mod intervenants;
pub mod modele;
mod parametres;
mod plan;
mod referentiel;
mod rencontres;
mod types;

use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente, Selection,
    Squelette,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_ORIENTATION: &str = "/web/orientation";

#[component]
pub fn PageOrientation() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Orientation"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Orientation".to_string()
            sous_titre="Calendrier daté et sourcé, types d'activités, fiche Avenir et formations cibles. Aucune date n'est codée en dur.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de paramétrer l'orientation."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : l'orientation se rattache à une année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let defaut = l.iter().find(|a| a.courante).or_else(|| l.first()).map(|a| a.id.to_string()).unwrap_or_default();
                let options: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), modele::libelle_annee(&a.libelle, a.courante))).collect();
                view! { <Sections annee=RwSignal::new(defaut) options=options/> }.into_any()
            }
        }}
    }
}

#[component]
fn Sections(annee: RwSignal<String>, options: Vec<(String, String)>) -> impl IntoView {
    let section = RwSignal::new("plan".to_string());
    let onglets = modele::SECTIONS
        .iter()
        .map(|(c, l)| OptionSegment::new(*c, *l))
        .collect::<Vec<_>>();
    // Autres années : sources possibles d'une reprise.
    let toutes = options.clone();
    view! {
        <Selection id="ori-annee" libelle="Année scolaire" valeur=annee options=options/>
        <Segmente nom="ori-section" legende="Section" options=onglets valeur=section/>
        {move || {
            let Ok(id) = annee.get().parse::<Uuid>() else { return ().into_any() };
            let autres: Vec<(String, String)> = toutes.iter().filter(|(v, _)| *v != id.to_string()).cloned().collect();
            match section.get().as_str() {
                "plan" => view! { <plan::Plan annee=id autres=autres/> }.into_any(),
                "activites" => view! { <activites::Activites annee=id/> }.into_any(),
                "rencontres" => view! { <rencontres::Rencontres annee=id/> }.into_any(),
                "intervenants" => view! { <intervenants::Intervenants/> }.into_any(),
                "calendrier" => view! { <calendrier::Calendrier annee=id autres=autres/> }.into_any(),
                "parametres" => view! { <parametres::Parametres annee=id/> }.into_any(),
                "types" => view! { <types::Types/> }.into_any(),
                "avenir" => view! { <referentiel::Referentiel annee=id autres=autres/> }.into_any(),
                _ => view! { <catalogue::Catalogue/> }.into_any(),
            }
        }}
    }
}
