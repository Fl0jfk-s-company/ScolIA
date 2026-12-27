//! Socle 36, lot SO6 : fonds social. `/web/suivi/fonds-social` (personnel) : budget de l'exercice (agrégats) et décisions à appliquer
//! (le gestionnaire voit l'identité à ce seul moment). `/web/suivi/aides` : les demandes d'aide de la famille et leur état.
//! La commission ne travaille que sur des dossiers anonymes (serveur). Le serveur décide des droits ; un refus s'affiche tel quel.

use ent_web_ui::{Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{etat_aide_libelle, libelle_nature_aide, montant_euros};
use super::GardePersonnel;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageFondsSocial() -> impl IntoView {
    view! {
        <Title text="Fonds social"/>
        <GardePersonnel titre="Fonds social" sous_titre="Budget de l'exercice et décisions à appliquer.">
            <ContenuFonds/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuFonds() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let budget = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_fonds_budget().await }
    });
    let a_appliquer = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_fonds_a_appliquer().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="fs-budget-titre">
            <h2 id="fs-budget-titre">"Budget"</h2>
            {move || match budget.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(_)) => view! { <EtatVide titre="Budget indisponible" message="Vous n'avez pas accès au budget du fonds."/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun exercice" message="Aucun exercice n'est ouvert."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|b| view! {
                        <li>{format!(
                            "{} : cantine {} sur {}, autres aides {} sur {}, appliqué {}",
                            b.annee,
                            montant_euros(b.engage_cantine_centimes), montant_euros(b.credit_cantine_centimes),
                            montant_euros(b.engage_general_centimes), montant_euros(b.credit_general_centimes),
                            montant_euros(b.applique_centimes))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        <section aria-labelledby="fs-appliquer-titre">
            <h2 id="fs-appliquer-titre">"Décisions à appliquer"</h2>
            {move || match a_appliquer.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p class="texte-attenue">"L'application des aides revient à une autre personne."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_appliquer.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à appliquer" message="Aucune décision n'attend d'être appliquée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|d| {
                        let id = d.decision_id;
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("Dossier {} : {} ({})", d.numero_anonyme, montant_euros(d.montant_accorde_centimes), libelle_nature_aide(&d.nature_code))}</p>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().suivi_fonds_appliquer(id).await
                                            .map(|()| "Aide appliquée (libellé neutre sur la facture).".to_string())
                                    });
                                })>"Appliquer"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Les demandes d'aide de la famille connectée.
#[component]
pub fn PageMesAides() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().suivi_fonds_mes_aides().await });
    view! {
        <Title text="Mes demandes d'aide"/>
        <EnTetePage titre="Mes demandes d'aide".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Vous n'avez fait aucune demande d'aide."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|a| view! {
                    <li class="jvs-ligne">
                        <p>{format!("{} · {} · demandé le {}", a.numero_anonyme, libelle_nature_aide(&a.nature_code), date_heure_paris(a.deposee_le))}</p>
                        <p>{format!("{}{}", etat_aide_libelle(&a.etat),
                            a.montant_accorde_centimes.map(|m| format!(" : {}", montant_euros(m))).unwrap_or_default())}</p>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}
