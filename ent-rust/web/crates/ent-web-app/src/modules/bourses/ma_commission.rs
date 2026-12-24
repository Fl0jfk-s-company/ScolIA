//! `/web/ma-commission` : un membre de la commission d'un fonds lit la vue **pseudonymisée** de ses fonds (référence opaque, cible,
//! montants, motif codé), jamais l'élève, sans export. Chaque lecture est journalisée par le serveur, qui juge l'appartenance :
//! sans désignation, la page est vide.

use ent_web_api::{DemandeFondsCommission, FondsCommission};
use ent_web_ui::{Badge, EnTetePage, EtatVide, Selection, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{euros, libelle_statut_fonds, ton_statut_fonds};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MA_COMMISSION: &str = "/web/ma-commission";

#[component]
pub fn PageMaCommission() -> impl IntoView {
    let fonds =
        LocalResource::new(|| async { session::client().bourses_mes_fonds_commission().await });
    view! {
        <Title text="Ma commission"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Ma commission".to_string()
            sous_titre="Demandes au fonds social, sans identité d'élève. Chaque consultation est enregistrée.".to_string()
        />
        {move || match fonds.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fonds.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune commission" message="Vous n'êtes membre de la commission d'aucun fonds."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Fonds liste=l/> }.into_any(),
        }}
    }
}

#[component]
fn Fonds(liste: Vec<FondsCommission>) -> impl IntoView {
    let choisi = RwSignal::new(liste.first().map(|f| f.id.to_string()).unwrap_or_default());
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|f| {
            (
                f.id.to_string(),
                format!(
                    "{} — {} ({})",
                    f.annee_scolaire, f.libelle, f.nature_libelle
                ),
            )
        })
        .collect();
    let statut = RwSignal::new(String::new());
    let filtres: Vec<(String, String)> = [
        ("", "Toutes"),
        ("commission", "En commission"),
        ("accordee", "Accordées"),
        ("refusee", "Refusées"),
    ]
    .iter()
    .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
    .collect();
    let demandes = LocalResource::new(move || {
        let (f, s) = (choisi.get(), statut.get());
        async move {
            match f.parse() {
                Ok(id) => session::client().bourses_commission_membre(id, &s).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    view! {
        <Selection id="brs-mc-fonds" libelle="Fonds" valeur=choisi options=options/>
        <Selection id="brs-mc-filtre" libelle="Afficher" valeur=statut options=filtres/>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande ne correspond."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|d| view! { <Ligne demande=d/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Ligne(demande: DemandeFondsCommission) -> impl IntoView {
    view! {
        <article class="pile carte">
            <h3>{demande.reference.clone()}" "<Badge libelle=libelle_statut_fonds(&demande.statut) ton=ton_statut_fonds(&demande.statut)/></h3>
            <p>{demande.cible_libelle.clone()}" · demandé : "<strong>{euros(demande.montant_demande_centimes)}</strong></p>
            {demande.montant_accorde_centimes.map(|m| view! { <p>"Accordé : "<strong>{euros(m)}</strong></p> })}
            {demande.motif_libelle.clone().map(|m| view! { <p>"Motif : "{m}</p> })}
        </article>
    }
}
