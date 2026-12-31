//! Doublons du catalogue (CDI-117, CDI-263) : réunir deux notices ou deux auteurs. Ce qui est absorbé n'est pas effacé.

use ent_types::cdi_campagne::FusionCdiDto;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::ligne_notice;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Liste de choix avec sa première ligne vide.
fn choix(invite: &str, lignes: Vec<(String, String)>) -> Vec<(String, String)> {
    std::iter::once((String::new(), invite.to_string()))
        .chain(lignes)
        .collect()
}

#[component]
pub fn FusionNotice(garder: Uuid, ecriture: Ecriture) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let doublon = RwSignal::new(String::new());
    let trouvees = LocalResource::new(move || {
        let t = q.get();
        async move {
            if t.trim().chars().count() < 3 {
                return Ok(Vec::new());
            }
            session::client().cdi_notices(&t, "", false, 20, 0).await
        }
    });
    view! {
        <details>
            <summary>"Réunir un doublon avec cette notice"</summary>
            <p class="texte-attenue">"Ses exemplaires, réservations et avis passent sur la notice affichée, puis le doublon est retiré du catalogue."</p>
            <ChampTexte id=format!("cdi-fusion-q-{garder}") libelle="Chercher le doublon (3 lettres au moins)" valeur=q genre="search"/>
            {move || {
                let lignes = trouvees.get().and_then(|r| r.ok()).unwrap_or_default().into_iter()
                    .filter(|n| n.id != garder)
                    .map(|n| (n.id.to_string(), ligne_notice(&n)))
                    .collect();
                view! { <Selection id=format!("cdi-fusion-n-{garder}") libelle="Doublon à absorber" valeur=doublon options=choix("Choisir…", lignes)/> }
            }}
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(absorbee_id) = Uuid::parse_str(&doublon.get_untracked()) else { return };
                ecriture.lancer(async move {
                    session::client().cdi_fusionner_notices(garder, &FusionCdiDto { absorbee_id }).await?;
                    doublon.set(String::new());
                    q.set(String::new());
                    Ok("Notices réunies.".to_string())
                })
            })>"Réunir les deux notices"</Bouton>
        </details>
    }
}

#[component]
pub fn FusionAuteurs() -> impl IntoView {
    let q = RwSignal::new(String::new());
    let garder = RwSignal::new(String::new());
    let absorbe = RwSignal::new(String::new());
    let auteurs = LocalResource::new(move || {
        let t = q.get();
        async move { session::client().cdi_autorites(&t).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| auteurs.refetch()));
    view! {
        <details>
            <summary>"Réunir deux auteurs saisis en double"</summary>
            <ChampTexte id="cdi-fa-q" libelle="Chercher un auteur" valeur=q genre="search"/>
            {move || {
                let lignes: Vec<(String, String)> = auteurs.get().and_then(|r| r.ok()).unwrap_or_default().into_iter()
                    .map(|a| {
                        let nom = match a.prenom.filter(|p| !p.is_empty()) {
                            Some(p) => format!("{p} {}", a.nom),
                            None => a.nom,
                        };
                        (a.id.to_string(), nom)
                    })
                    .collect();
                view! {
                    <Selection id="cdi-fa-garder" libelle="Auteur à garder" valeur=garder options=choix("Choisir…", lignes.clone())/>
                    <Selection id="cdi-fa-absorbe" libelle="Doublon à absorber" valeur=absorbe options=choix("Choisir…", lignes)/>
                }
            }}
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Ok(g), Ok(absorbee_id)) = (Uuid::parse_str(&garder.get_untracked()), Uuid::parse_str(&absorbe.get_untracked())) else { return };
                ecriture.lancer(async move {
                    session::client().cdi_fusionner_autorites(g, &FusionCdiDto { absorbee_id }).await?;
                    absorbe.set(String::new());
                    Ok("Auteurs réunis.".to_string())
                })
            })>"Réunir les deux auteurs"</Bouton>
        </details>
    }
}
