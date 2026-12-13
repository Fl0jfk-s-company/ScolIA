//! Entretiens d'orientation à traiter : compte rendu minimal, suites partagées avec la famille, annulation.
//! La famille ne lit que les suites publiées, jamais les points abordés.

use ent_web_api::EntretienOri;
use ent_web_ui::{
    Alerte, Badge, Bouton, EtatVide, Niveau, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::modele::{libelle_etat_entretien, plage_fr};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Entretiens() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_entretiens_a_traiter().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-ent">
            <h2 id="ori-ent" class="vs-section-titre">"Entretiens à traiter"</h2>
            <Alerte niveau=Niveau::Info titre="Le compte rendu reste minimal. Seules les suites convenues, une fois partagées, sont visibles de la famille."/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucun entretien demandé ou planifié dans votre périmètre."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| view! { <Fiche e=e ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(e: EntretienOri, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let points = RwSignal::new(String::new());
    let suites = RwSignal::new(String::new());
    view! {
        <details>
            <summary>
                <strong>{e.motif.clone()}</strong> " "
                <Badge libelle=libelle_etat_entretien(&e.etat) ton=TonEtat::Neutre/>
                {e.prevu_le.map(|d| view! { " " {plage_fr(d, d)} })}
                {e.lieu.clone().map(|l| view! { " · " {l} })}
            </summary>
            <ZoneTexte id=format!("ori-ent-{id}-points") libelle="Points abordés" valeur=points/>
            <ZoneTexte id=format!("ori-ent-{id}-suites") libelle="Suites convenues" valeur=suites/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let p = points.get_untracked().trim().to_string();
                    if p.is_empty() { return }
                    let s = Some(suites.get_untracked().trim().to_string()).filter(|x| !x.is_empty());
                    ecriture.lancer(async move {
                        session::client().ori_entretien_tenir(id, &p, s.as_deref()).await?;
                        Ok("Entretien tenu.".to_string())
                    });
                })>"Enregistrer le compte rendu"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_entretien_publier_suites(id).await?;
                        Ok("Suites partagées avec la famille.".to_string())
                    });
                })>"Partager les suites"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_entretien_annuler(id).await?;
                        Ok("Entretien annulé.".to_string())
                    });
                })>"Annuler"</Bouton>
            </div>
        </details>
    }
}
