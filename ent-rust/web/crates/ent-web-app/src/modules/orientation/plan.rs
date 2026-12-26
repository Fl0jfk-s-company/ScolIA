//! Plan d'orientation de l'année : par niveau, objectifs et demi-journées prévues, avec ce qui est déjà planifié.

use ent_web_api::PlanNiveauOri;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::gestes::{CopieAnnee, Reconduction, SansActivite};
use super::modele::libelle_couverture;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Plan() -> impl IntoView {
    let plan = LocalResource::new(|| async { session::client().ori_plan().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| plan.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-plan">
            <h2 id="ori-plan" class="vs-section-titre">"Plan d'orientation de l'année"</h2>
            <CopieAnnee quoi=Reconduction::Plan ecriture=ecriture/>
            <Alerte niveau=Niveau::Info titre="Pour chaque niveau : les objectifs et le nombre de demi-journées d'orientation prévues. Un niveau sans activité prévue est signalé à combler."/>
            {move || match plan.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du plan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun niveau" message="Aucun niveau n'est déclaré dans l'établissement."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|n| view! { <Ligne n=n ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(n: PlanNiveauOri, ecriture: Ecriture) -> impl IntoView {
    let niveau = n.niveau_id;
    let version = Some(n.version).filter(|v| *v > 0);
    let objectifs = RwSignal::new(n.objectifs.clone().unwrap_or_default());
    let demi = RwSignal::new(n.demi_journees_prevues.to_string());
    let ton = if n.trou {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    };
    view! {
        <details>
            <summary>
                <strong>{n.niveau.clone()}</strong> " "
                <Badge libelle=libelle_couverture(n.planifiees, n.demi_journees_prevues, n.trou) ton=ton/>
                " (" {n.tenues} " tenue(s))"
            </summary>
            <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let Ok(d) = demi.get_untracked().trim().parse::<i16>() else { return };
                let o = Some(objectifs.get_untracked().trim().to_string()).filter(|x| !x.is_empty());
                ecriture.lancer(async move {
                    session::client().ori_plan_maj(niveau, o.as_deref(), d, version).await?;
                    Ok("Plan enregistré.".to_string())
                });
            }>
                <ZoneTexte id=format!("ori-plan-{niveau}-obj") libelle="Objectifs du niveau" valeur=objectifs/>
                <ChampTexte id=format!("ori-plan-{niveau}-dj") libelle="Demi-journées prévues" valeur=demi genre="number"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
            <SansActivite niveau=niveau/>
        </details>
    }
}
