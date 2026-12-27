//! Pilotage et conformité du matériel (socle 44, RM10 et RM12). Les sections n'apparaissent que si le serveur accepte
//! la lecture (aucune règle de droit ici).

mod modele;
mod sections;

use ent_web_ui::{EnTetePage, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePilotage() -> impl IntoView {
    let miennes = LocalResource::new(|| async { session::client().pilotage_mes_donnees().await });
    let indicateurs =
        LocalResource::new(|| async { session::client().materiel_pilotage_indicateurs().await });
    let cfc = LocalResource::new(|| async { session::client().pilotage_cfc().await });
    let oeuvres =
        LocalResource::new(|| async { session::client().pilotage_cfc_mes_oeuvres().await });
    let purge = LocalResource::new(|| async { session::client().pilotage_purge_apercu().await });
    let durees = LocalResource::new(|| async { session::client().pilotage_conservation().await });
    let journal = LocalResource::new(|| async { session::client().pilotage_consultations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        miennes.refetch();
        cfc.refetch();
        oeuvres.refetch();
        purge.refetch();
        durees.refetch();
        journal.refetch();
    }));
    view! {
        <Title text="Pilotage du matériel"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Pilotage du matériel".to_string()
            sous_titre="Indicateurs, déclaration de copies et conservation des données.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || indicateurs.get().and_then(Result::ok).map(|i| view! { <sections::Indicateurs i=i/> })}
        {move || cfc.get().and_then(Result::ok).map(|t| view! { <sections::Cfc t=t ecriture=ecriture/> })}
        {move || oeuvres.get().and_then(Result::ok).map(|m| view! { <sections::MesOeuvres m=m ecriture=ecriture/> })}
        {move || durees.get().and_then(Result::ok).map(|c| view! { <sections::Conservation c=c ecriture=ecriture/> })}
        {move || purge.get().and_then(Result::ok).map(|p| view! { <sections::Purge p=p ecriture=ecriture/> })}
        {move || journal.get().and_then(Result::ok).map(|l| view! { <sections::Journal l=l/> })}
        {move || match miennes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| miennes.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <sections::MesDonnees d=d/> }.into_any(),
        }}
    }
}
