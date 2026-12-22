//! Entretiens professionnels (socle 49, lot RH8) : `/web/rh/entretiens`. Les entretiens de parcours, bilans à huit ans et
//! retours d'absence à tenir ou en retard. Aucun nom ni nature d'absence : le serveur ne lit jamais le motif.
//! Le serveur reste l'autorité (droit `rh.entretiens.gerer`).

pub mod modele;

use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{libelle_type, phrase_echeance, ton};

#[component]
pub fn PageEntretiens() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Entretiens RH"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Entretiens professionnels".to_string()
            sous_titre="Ce qui doit être tenu : parcours tous les quatre ans, bilan à huit ans, retour d'absence.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_entretiens_rh() {
            view! { <Echeances/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui conduit les entretiens professionnels."/> }.into_any()
        }}
    }
}

#[component]
fn Echeances() -> impl IntoView {
    let horizon = RwSignal::new(60u32);
    let liste = LocalResource::new(move || {
        let h = horizon.get();
        async move {
            session::client()
                .rh_entretiens_echeances(aujourdhui(), h)
                .await
        }
    });
    // Sans le droit de lire les dossiers, la liste reste vide et les lignes gardent leur libellé.
    let salaries = LocalResource::new(move || async move {
        session::client().rh_salaries().await.unwrap_or_default()
    });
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
                                <span>{move || salaries.get().and_then(|s| s.iter().find(|x| x.id == e.salarie_id).map(|x| format!("Matricule {}", x.matricule)))}</span>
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
