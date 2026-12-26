//! Réglages du suivi (par établissement) : périodicité des entretiens, retour d'absence, demande de formation.

use ent_types::paie_rh::ReglagesSuiviDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Squelette};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Reglages(modifiable: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reglages = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_reglages_suivi().await }
    });
    view! {
        <section class="rhe-section" aria-labelledby="suivi-reglages">
            <h2 id="suivi-reglages" class="vs-section-titre">"Réglages de l'établissement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglages.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/> }.into_any(),
                Some(Ok(r)) if !modifiable => view! {
                    <p>{format!(
                        "Entretien de parcours tous les {} mois ; retour d'absence à partir de {} jours, à tenir sous {} jours ; demande de formation par le salarié : {}.",
                        r.parcours_mois, r.retour_absence_jours, r.delai_retour_jours,
                        if r.demande_par_salarie { "oui" } else { "non" },
                    )}</p>
                }.into_any(),
                Some(Ok(r)) => view! { <Formulaire r=r ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Formulaire(r: ReglagesSuiviDto, ecriture: Ecriture) -> impl IntoView {
    let mois = RwSignal::new(r.parcours_mois.to_string());
    let absence = RwSignal::new(r.retour_absence_jours.to_string());
    let delai = RwSignal::new(r.delai_retour_jours.to_string());
    let salarie = RwSignal::new(r.demande_par_salarie);
    let enregistrer = Callback::new(move |_| {
        let (m, a, d, s) = (
            mois.get_untracked(),
            absence.get_untracked(),
            delai.get_untracked(),
            salarie.get_untracked(),
        );
        ecriture.lancer(async move {
            let nombre = |t: &str| {
                t.trim()
                    .parse::<i32>()
                    .map_err(|_| ApiError::Invalide("Indiquez des nombres entiers.".into()))
            };
            session::client()
                .rh_fixer_reglages_suivi(&ReglagesSuiviDto {
                    parcours_mois: nombre(&m)?,
                    retour_absence_jours: nombre(&a)?,
                    delai_retour_jours: nombre(&d)?,
                    demande_par_salarie: s,
                })
                .await?;
            Ok("Réglages enregistrés.".to_string())
        });
    });
    view! {
        <div class="rhe-formulaire">
            <ChampTexte id="r-mois" libelle="Entretien de parcours tous les (mois, 48 au plus)" valeur=mois inputmode="numeric"/>
            <ChampTexte id="r-absence" libelle="Retour d'absence à partir de (jours)" valeur=absence inputmode="numeric"/>
            <ChampTexte id="r-delai" libelle="À tenir dans les (jours après la reprise)" valeur=delai inputmode="numeric"/>
            <Case id="r-salarie" libelle="Le salarié peut demander une formation lui-même" coche=salarie/>
            <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer les réglages"</Bouton>
        </div>
    }
}
