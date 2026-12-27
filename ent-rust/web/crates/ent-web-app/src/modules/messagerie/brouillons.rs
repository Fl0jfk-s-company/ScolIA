//! Mes brouillons (`/web/messages/brouillons`) : reprendre, envoyer ou supprimer.

use ent_web_api::Brouillon;
use ent_web_ui::{Alerte, Bouton, Confirmation, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{en_local, libelle_date_heure};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageBrouillons() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().brouillons_messages().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Brouillons"/>
        <EnTetePage surtitre="Messagerie".to_string() titre="Brouillons".to_string() sous_titre="Vos messages commencés et pas encore envoyés.".to_string()/>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des brouillons…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun brouillon"/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="msg-suivi-liste">
                    {l.into_iter().map(|b| view! { <LigneBrouillon brouillon=b ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneBrouillon(brouillon: Brouillon, ecriture: Ecriture) -> impl IntoView {
    let supprimer = RwSignal::new(false);
    let id = brouillon.id;
    let date = en_local(&brouillon.maj_le.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default();
    let envoyer = move || {
        ecriture.lancer(async move {
            session::client().envoyer_brouillon(id).await?;
            Ok("Message envoyé.".to_string())
        });
    };
    let oter = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client().supprimer_brouillon(id).await?;
            Ok("Brouillon supprimé.".to_string())
        });
    });
    view! {
        <li class="carte">
            <p><strong>{if brouillon.sujet.is_empty() { "Réponse".to_string() } else { brouillon.sujet.clone() }}</strong>" · "{date}</p>
            <p class="msg__corps">{brouillon.corps.clone()}</p>
            <div class="msg-suivi-actions">
                {brouillon.fil_id.map(|f| view! { <a href=format!("/web/messages/{f}")>"Voir la conversation"</a> })}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| supprimer.set(true))>"Supprimer"</Bouton>
                <Bouton on_click=Callback::new(move |_| envoyer())>"Envoyer"</Bouton>
            </div>
            <Confirmation
                ouvert=supprimer
                id=format!("brouillon-{id}")
                titre="Supprimer ce brouillon ?"
                message="Son texte sera perdu."
                libelle_confirmer="Supprimer"
                danger=true
                on_confirmer=oter
            />
        </li>
    }
}
