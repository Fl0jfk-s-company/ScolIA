//! « Mots à signer » (`/web/messages/a-signer`) : la famille (ou l'élève majeur) lit et signe les mots de son
//! carnet ; le personnel suit les signatures encore attendues sur ses propres mots. Le serveur juge qui peut signer.

use ent_web_api::{ApiError, MotASigner, MotCarnet};
use ent_web_ui::{Alerte, Bouton, Confirmation, EnTetePage, EtatVide, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::complements::FormulaireMotFamille;
use super::modele::{en_local, libelle_date_heure, libelle_type_mot};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Élèves dont la personne connectée peut lire le carnet : ses enfants, ou pour un élève celui de ses fils.
async fn eleves_du_carnet() -> Result<Vec<Uuid>, ApiError> {
    let client = session::client();
    if let Ok(enfants) = client.enfants_messagerie().await {
        return Ok(enfants.into_iter().map(|e| e.id).collect());
    }
    let mut ids: Vec<Uuid> = client
        .boite_messages(false)
        .await?
        .into_iter()
        .map(|f| f.eleve_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

async fn mots_de_ma_famille() -> Result<Vec<MotCarnet>, ApiError> {
    let client = session::client();
    let mut mots = Vec::new();
    for eleve in eleves_du_carnet().await? {
        mots.extend(
            client
                .carnet_eleve(eleve)
                .await?
                .into_iter()
                .filter(|m| m.signature_requise && !m.signature_complete && !m.signe_par_moi),
        );
    }
    mots.sort_by_key(|m| m.cree_le);
    Ok(mots)
}

#[component]
pub fn PageMotsASigner() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mots à signer"/>
        {move || {
            if droits.get().messagerie_personnel {
                view! { <SignaturesAttendues/> }.into_any()
            } else {
                view! { <MotsDeLaFamille/> }.into_any()
            }
        }}
    }
}

fn date_du_mot(cree_le: &chrono::DateTime<chrono::Utc>) -> String {
    en_local(&cree_le.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default()
}

#[component]
fn SignaturesAttendues() -> impl IntoView {
    let mots = LocalResource::new(|| async { session::client().mots_a_signer().await });
    view! {
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Signatures attendues".to_string()
            sous_titre="Vos mots dont la signature des familles manque encore.".to_string()
        />
        {move || match mots.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des mots…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mots.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien en attente" message="Tous vos mots sont signés."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="msg-suivi-liste">
                    {l.into_iter().map(|m: MotASigner| view! {
                        <li class="carte">
                            <p><strong>{libelle_type_mot(&m.type_mot)}</strong>" · "{date_du_mot(&m.cree_le)}</p>
                            <p>{format!("{} signature(s) sur {}", m.signatures_recues, m.signatures_attendues)}</p>
                            <a href=format!("/web/messages/{}", m.fil_id)>"Ouvrir la conversation"</a>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn MotsDeLaFamille() -> impl IntoView {
    let mots = LocalResource::new(mots_de_ma_famille);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mots.refetch()));
    view! {
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Mots à signer".to_string()
            sous_titre="Lisez chaque mot puis signez pour confirmer que vous en avez pris connaissance.".to_string()
        />
        <FormulaireMotFamille on_envoye=Callback::new(move |_| mots.refetch())/>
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
fn LigneMot(mot: MotCarnet, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let id = mot.message_id;
    let date = date_du_mot(&mot.cree_le);
    let signer = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client().signer_mot(id).await?;
            Ok("Mot signé.".to_string())
        });
    });
    view! {
        <li class="carte">
            <p><strong>{libelle_type_mot(&mot.type_mot)}</strong>" · "{date}</p>
            <p>{mot.corps.clone()}</p>
            <div class="msg-suivi-actions">
                <a href=format!("/web/messages/{}", mot.fil_id)>"Voir la conversation"</a>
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
