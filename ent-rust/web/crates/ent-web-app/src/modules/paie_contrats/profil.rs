//! Profil de cotisation d'un contrat (RHP-283) : sans lui, le salarié ne se calcule pas. Une proposition est affichée, la
//! gestionnaire la confirme ou la corrige ; rien n'est enregistré d'office.

use ent_types::paie_rh::ProfilsContratDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::dossier_paie::{corps_profil, libelle_population, POPULATIONS};
use super::modele::phrase_periode;
use super::Geste;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn Profil(
    contrat: Uuid,
    geste: RwSignal<Option<Geste>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let profils = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_profils_contrat(contrat).await }
    });
    view! {
        <section class="rhe-preuve" aria-label="Profil de cotisation">
            <strong>"Profil de cotisation"</strong>
            {move || match profils.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du profil…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| profils.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <Formulaire contrat=contrat donnees=p ecriture=ecriture/> }.into_any(),
            }}
            <div class="rhe-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Formulaire(contrat: Uuid, donnees: ProfilsContratDto, ecriture: Ecriture) -> impl IntoView {
    let p = donnees.proposition.clone();
    let courant = donnees.profils.first().cloned();
    let du = RwSignal::new(
        p.as_ref()
            .map(|p| p.du.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let population = RwSignal::new(
        p.as_ref()
            .map(|p| p.population.clone())
            .or_else(|| courant.as_ref().map(|c| c.population.clone()))
            .unwrap_or_default(),
    );
    let classification = RwSignal::new(
        p.as_ref()
            .and_then(|p| p.classification.clone())
            .or_else(|| courant.as_ref().and_then(|c| c.classification.clone()))
            .unwrap_or_default(),
    );
    let prevoyance = RwSignal::new(
        p.as_ref()
            .map(|p| p.couvert_prevoyance)
            .or_else(|| courant.as_ref().map(|c| c.couvert_prevoyance))
            .unwrap_or(true),
    );
    let mutuelle = RwSignal::new(
        p.as_ref()
            .map(|p| p.couvert_mutuelle)
            .or_else(|| courant.as_ref().map(|c| c.couvert_mutuelle))
            .unwrap_or(true),
    );
    let options: Vec<(String, String)> = POPULATIONS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let confirmer = Callback::new(move |_| {
        let saisie = corps_profil(
            &du.get_untracked(),
            &population.get_untracked(),
            &classification.get_untracked(),
            prevoyance.get_untracked(),
            mutuelle.get_untracked(),
        );
        ecriture.lancer(async move {
            let corps = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .paie_affecter_profil(contrat, &corps)
                .await?;
            Ok("Profil de cotisation enregistré.".to_string())
        });
    });
    view! {
        {if donnees.profils.is_empty() {
            view! { <p role="status">"Aucun profil : la paie ne peut pas être calculée pour ce salarié."</p> }.into_any()
        } else {
            view! {
                <ul class="rhe-liste">
                    {donnees.profils.into_iter().map(|x| view! {
                        <li class="rhe-ligne">
                            <strong>{libelle_population(&x.population)}</strong>
                            {x.classification.map(|c| view! { <span>{format!("classification {c}")}</span> })}
                            <span>{phrase_periode(x.du, x.au)}</span>
                            <span class="texte-attenue">{format!(
                                "Prévoyance : {} ; complémentaire santé : {}",
                                if x.couvert_prevoyance { "oui" } else { "non" },
                                if x.couvert_mutuelle { "oui" } else { "non" },
                            )}</span>
                        </li>
                    }).collect_view()}
                </ul>
                <p>"Pour changer de profil, indiquez la date à partir de laquelle le nouveau s'applique."</p>
            }.into_any()
        }}
        {p.map(|p| view! { <p class="texte-attenue">{format!("Proposition à confirmer : {}.", p.motif)}</p> })}
        <ChampTexte id="prof-du" libelle="Applicable à partir du" valeur=du genre="date" requis=true/>
        <Selection id="prof-population" libelle="Population" valeur=population options=options requis=true/>
        {move || (!matches!(population.get().as_str(), "apprenti" | "stagiaire")).then(|| view! {
            <ChampTexte id="prof-classification" libelle="Classification EPNL (facultative, par exemple a1)" valeur=classification/>
        })}
        <Case id="prof-prevoyance" libelle="Couvert par la prévoyance" coche=prevoyance/>
        <Case id="prof-mutuelle" libelle="Couvert par la complémentaire santé" coche=mutuelle/>
        <div class="rhe-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=confirmer>"Confirmer le profil"</Bouton>
        </div>
    }
}
