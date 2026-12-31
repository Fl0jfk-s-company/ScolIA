//! Signalements ouverts (`/web/messages/signalements`) : la direction lit le fil concerné puis classe, gèle la
//! conversation ou note la transmission. Le serveur refuse tout autre compte.

use ent_web_api::SignalementOuvert;
use ent_web_ui::{Alerte, Bouton, Confirmation, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{en_local, libelle_date_heure, libelle_motif};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageSignalements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().signalements_messagerie().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Signalements de messagerie"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Signalements".to_string()
            sous_titre="Conversations signalées, à lire puis à traiter.".to_string()
        />
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des signalements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun signalement ouvert"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="msg-suivi-liste">
                    {l.into_iter().map(|s| view! { <LigneSignalement signalement=s ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneSignalement(signalement: SignalementOuvert, ecriture: Ecriture) -> impl IntoView {
    let geler = RwSignal::new(false);
    let id = signalement.id;
    let date = en_local(&signalement.cree_le.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default();
    let traiter = move |decision: &'static str, fait: &'static str| {
        ecriture.lancer(async move {
            session::client().traiter_signalement(id, decision).await?;
            Ok(fait.to_string())
        });
    };
    view! {
        <li class="carte">
            <p><strong>{libelle_motif(&signalement.motif).to_string()}</strong>" · "{date}</p>
            <p>
                <a href=format!("/web/messages/{}", signalement.fil_id)>"Lire la conversation"</a>
                " · "
                <a href=super::supervision::adresse_supervision(signalement.fil_id)>"Consultation motivée (boîte de service ou fil interne)"</a>
            </p>
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| traiter("classe", "Signalement classé."))>
                    "Classer sans suite"
                </Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| traiter("transmis", "Transmission notée."))>
                    "Noter comme transmis"
                </Bouton>
                <Bouton on_click=Callback::new(move |_| geler.set(true))>"Geler la conversation"</Bouton>
            </div>
            <Confirmation
                ouvert=geler
                id=format!("signalement-geler-{id}")
                titre="Geler cette conversation ?"
                message="Plus aucun message ne pourra être retiré, ni la conversation close ou purgée, jusqu'à la levée du gel."
                libelle_confirmer="Geler"
                on_confirmer=Callback::new(move |_| traiter("gel", "Conversation gelée."))
            />
        </li>
    }
}
