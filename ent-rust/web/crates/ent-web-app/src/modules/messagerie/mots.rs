//! « Mots à signer » (`/web/messages/a-signer`) : la famille (ou l'élève majeur) voit les mots dont la signature
//! manque, les ouvre pour les lire et les signe. Le serveur dit qui peut signer.

use ent_web_api::MotASigner;
use ent_web_ui::{Alerte, Bouton, Confirmation, EnTetePage, EtatVide, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{en_local, libelle_date_heure, libelle_type_mot};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageMotsASigner() -> impl IntoView {
    let mots = LocalResource::new(|| async { session::client().mots_a_signer().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mots.refetch()));
    view! {
        <Title text="Mots à signer"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Mots à signer".to_string()
            sous_titre="Lisez chaque mot puis signez pour confirmer que vous en avez pris connaissance.".to_string()
        />
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match mots.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mots…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mots.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signer" message="Tous les mots reçus sont signés."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="msg-suivi-liste">
                    {l.into_iter().map(|m| view! { <LigneMot mot=m ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneMot(mot: MotASigner, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let id = mot.message_id;
    let date = en_local(&mot.cree_le.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default();
    let signer = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client().signer_mot(id).await?;
            Ok("Mot signé.".to_string())
        });
    });
    view! {
        <li class="carte">
            <p><strong>{libelle_type_mot(&mot.type_mot)}</strong>" · "{date}</p>
            <p>{format!("{} signature(s) sur {}", mot.signatures_recues, mot.signatures_attendues)}</p>
            <div class="msg-suivi-actions">
                <a href=format!("/web/messages/{}", mot.fil_id)>"Lire le mot"</a>
                <Bouton on_click=Callback::new(move |_| confirmer.set(true))>"Signer"</Bouton>
            </div>
            <Confirmation
                ouvert=confirmer
                id=format!("mot-signer-{id}")
                titre="Signer ce mot ?"
                message="Votre signature atteste que vous l'avez lu. Elle ne s'annule pas."
                libelle_confirmer="Signer"
                on_confirmer=signer
            />
        </li>
    }
}
