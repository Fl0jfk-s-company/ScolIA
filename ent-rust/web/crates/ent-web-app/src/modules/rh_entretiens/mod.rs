//! Entretiens professionnels (socle 49, lot RH8) : `/web/rh/entretiens`. Les entretiens de parcours, bilans à huit ans et
//! retours d'absence à tenir ou en retard. Aucun nom ni nature d'absence : le serveur ne lit jamais le motif.
//! Le serveur reste l'autorité (droit `rh.entretiens.gerer`).

mod entretiens;
mod formation;
pub mod modele;
mod mon_suivi;
mod obligations;
mod reglages;

pub use mon_suivi::MonSuivi;

use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use std::collections::HashMap;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{libelle_type, phrase_echeance, ton};

/// Noms des salariés pour les listes (identité minimale rendue par le serveur).
pub(crate) type Noms = HashMap<Uuid, String>;

#[component]
pub fn PageEntretiens() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Entretiens RH"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Entretiens et formation".to_string()
            sous_titre="Entretiens professionnels, demandes de formation, plan et sessions.".to_string()
        />
        {move || {
            let m = moteur.get();
            let (ent, form) = (m.peut_gerer_entretiens_rh(), m.peut_gerer_formation_rh());
            if droits.get().personnel && (ent || form) {
                view! { <Gestion entretiens_ouverts=ent formation_ouverte=form parametre=m.peut_parametrer_paie()/> }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui conduit les entretiens ou tient la formation."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Gestion(entretiens_ouverts: bool, formation_ouverte: bool, parametre: bool) -> impl IntoView {
    let salaries = LocalResource::new(|| async { session::client().rh_suivi_salaries().await });
    view! {
        {move || match salaries.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des salariés…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let noms: Noms = l.iter().map(|s| (s.id, modele::libelle_salarie(&s.matricule, s.nom.as_deref()))).collect();
                let options: Vec<(String, String)> = l.iter()
                    .map(|s| (s.id.to_string(), modele::libelle_salarie(&s.matricule, s.nom.as_deref())))
                    .collect();
                view! {
                    {entretiens_ouverts.then(|| view! {
                        <Echeances noms=noms.clone()/>
                        <entretiens::Entretiens noms=noms.clone() options=options.clone()/>
                    })}
                    {formation_ouverte.then(|| view! {
                        <formation::Formation noms=noms.clone() options=options.clone()/>
                        <obligations::Obligations/>
                    })}
                    <reglages::Reglages modifiable=parametre/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Echeances(noms: Noms) -> impl IntoView {
    let horizon = RwSignal::new(60u32);
    let liste = LocalResource::new(move || {
        let h = horizon.get();
        async move {
            session::client()
                .rh_entretiens_echeances(aujourdhui(), h)
                .await
        }
    });
    let noms = StoredValue::new(noms);
    view! {
        <div class="rhe-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(30))>"30 jours"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(60))>"60 jours"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| horizon.set(180))>"6 mois"</Bouton>
        </div>
        <section class="rhe-section" aria-labelledby="ent-titre">
            <h2 id="ent-titre" class="vs-section-titre">"Entretiens à tenir"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des entretiens…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à tenir" message="Aucun entretien en retard ou proche."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_type(&e.type_entretien)}</strong>
                                <span>{noms.with_value(|n| n.get(&e.salarie_id).cloned())}</span>
                                <span>{phrase_echeance(e.echeance_le, e.en_retard)}</span>
                                <Badge libelle=if e.en_retard { "En retard" } else { "À venir" } ton=ton(e.en_retard)/>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
