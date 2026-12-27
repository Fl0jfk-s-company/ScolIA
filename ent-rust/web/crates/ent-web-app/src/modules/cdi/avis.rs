//! **Relances et avis** (socle 45, §10.5) : le serveur propose, la personne coche et confirme. Rien ne part tout seul d'ici.

use ent_types::cdi_avis::*;
use ent_web_ui::{Bouton, Case, Confirmation, EtatVide, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Avis(parametrer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_avis_a_envoyer().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Préparation des avis…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(a)) => view! { <Liste a=a ecriture=ecriture/> }.into_any(),
        }}
        {parametrer.then(|| view! { <Reglage ecriture=ecriture version=version/> })}
    }
}

#[component]
fn Liste(a: AvisAEnvoyerDto, ecriture: Ecriture) -> impl IntoView {
    if a.avis.is_empty() {
        return view! { <EtatVide titre="Aucun avis à envoyer" message="Rappels, retards, réservations et manuels à rendre apparaîtront ici."/> }.into_any();
    }
    let envoi_possible = a.envoi_possible;
    // Une case par avis joignable, cochée d'office.
    let cases: Vec<(AvisCdiDto, RwSignal<bool>)> = a
        .avis
        .into_iter()
        .map(|x| {
            let coche = RwSignal::new(x.destinataires > 0);
            (x, coche)
        })
        .collect();
    let choix: Vec<(String, RwSignal<bool>)> = cases
        .iter()
        .filter(|(x, _)| x.destinataires > 0)
        .map(|(x, c)| (x.cle.clone(), *c))
        .collect();
    let choix = StoredValue::new(choix);
    let cochees = move || {
        choix.with_value(|l| {
            l.iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>()
        })
    };
    let confirmer = RwSignal::new(false);
    view! {
        <ul class="voy-liste voy-liste--simple">
            {cases.into_iter().enumerate().map(|(i, (x, coche))| view! {
                <li class="voy-ligne">
                    {if x.destinataires > 0 {
                        view! { <Case id=format!("cdi-avis-{i}") libelle=x.libelle coche=coche/> }.into_any()
                    } else {
                        view! { <span>{format!("{} · aucun compte : à dire de vive voix", x.libelle)}</span> }.into_any()
                    }}
                </li>
            }).collect_view()}
        </ul>
        {(!envoi_possible).then(|| view! { <p class="texte-attenue">"Aucun envoi le week-end ni pendant les vacances et les fermetures."</p> })}
        <Bouton variante=Variante::Primaire desactive=!envoi_possible en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            if cochees().is_empty() {
                ecriture.erreur.set(Some("Cochez au moins un avis.".into()));
            } else {
                confirmer.set(true);
            }
        })>"Envoyer les avis cochés"</Bouton>
        <Confirmation ouvert=confirmer id="cdi-avis-confirmer" titre="Envoyer les avis cochés ?"
            message="Les personnes concernées les recevront dans ScolIA, et par e-mail ou sur leur téléphone selon leurs préférences."
            libelle_confirmer="Envoyer"
            on_confirmer=Callback::new(move |_| {
                let e = EnvoyerAvisCdi { cles: cochees() };
                ecriture.lancer(async move {
                    let n = session::client().cdi_envoyer_avis(&e).await?;
                    Ok(format!("{n} avis envoyé(s)."))
                });
            })/>
    }
    .into_any()
}

#[component]
fn Reglage(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let reglage = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_reglage_avis().await }
    });
    view! {
        {move || match reglage.get() {
            Some(Ok(r)) => {
                let titres = RwSignal::new(r.titre_parents_moins_15);
                let pp = RwSignal::new(r.information_pp);
                view! {
                    <section aria-labelledby="cdi-avis-reglage">
                        <h3 id="cdi-avis-reglage" class="vs-section-titre">"Réglages des avis"</h3>
                        <Case id="cdi-avis-titres" libelle="Avant 15 ans, les responsables voient le titre d'un document en retard de 21 jours" coche=titres/>
                        <Case id="cdi-avis-pp" libelle="Informer le professeur principal après 45 jours (nombre, sans titre)" coche=pp/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let r = ReglageAvisCdi { titre_parents_moins_15: titres.get_untracked(), information_pp: pp.get_untracked() };
                            ecriture.lancer(async move {
                                session::client().cdi_regler_avis(&r).await.map(|()| "Réglages enregistrés.".to_string())
                            });
                        })>"Enregistrer"</Bouton>
                    </section>
                }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            None => ().into_any(),
        }}
    }
}
