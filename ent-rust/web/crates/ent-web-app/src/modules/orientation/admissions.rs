//! Admissions (OR8) : état d'admission déclaré par chaque élève, vu du personnel dans son périmètre.
//! L'élève déclare lui-même ; le personnel lit et relance.

use ent_web_api::LigneAdmissionOri;
use ent_web_ui::{Badge, EtatVide, Squelette, TonEtat};
use leptos::prelude::*;

use super::modele::date_fr;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle(e: Option<&str>) -> &'static str {
    match e {
        Some("accepte") => "Proposition acceptée",
        Some("en_attente") => "En attente",
        Some("sans_proposition") => "Sans proposition",
        Some("demission") => "Démission",
        _ => "Pas encore déclaré",
    }
}

fn ton(e: Option<&str>) -> TonEtat {
    match e {
        Some("accepte") => TonEtat::Ok,
        Some("sans_proposition") | Some("demission") => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn Admissions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_admissions().await });
    view! {
        <section class="fgc-section" aria-labelledby="ori-adm">
            <h2 id="ori-adm" class="vs-section-titre">"Admissions de l'enseignement supérieur"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Aucun élève de votre périmètre."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <Ligne a=a/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(a: LigneAdmissionOri) -> impl IntoView {
    let e = a.etat.clone();
    view! {
        <p>
            <strong>{a.nom.clone()} " " {a.prenom.clone()}</strong> " "
            <Badge libelle=libelle(e.as_deref()) ton=ton(e.as_deref())/>
            {a.voeux_confirmes_le.map(|d| view! { " · vœux confirmés le " {date_fr(d)} })}
        </p>
    }
}
