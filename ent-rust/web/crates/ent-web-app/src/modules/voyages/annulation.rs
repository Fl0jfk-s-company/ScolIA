//! Sortie annulée : qui sera prévenu (calcul serveur), puis envoi confirmé une seule fois.

use ent_types::voyages::SortieDetailDto;
use ent_web_api::{AnnulationDto, ApiError};
use ent_web_ui::{Alerte, Bouton, Niveau, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Annulation(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible =
        d.sortie.etat == "annulee" && (d.acces.porteur || d.acces.valider || d.acces.modifier);
    visible.then(move || {
        let apercu = LocalResource::new(move || async move { session::client().voyage_annulation(id).await });
        view! {
            <section aria-labelledby="voy-annulation">
                <h2 id="voy-annulation" class="vs-section-titre">"Prévenir de l'annulation"</h2>
                {move || match apercu.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des personnes à prévenir…"/> }.into_any(),
                    Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                    Some(Ok(a)) => view! { <Contenu id=id a=a ecriture=ecriture/> }.into_any(),
                }}
            </section>
        }
    })
}

#[component]
fn Contenu(id: Uuid, a: AnnulationDto, ecriture: Ecriture) -> impl IntoView {
    let deja = a.prevenus_le.clone();
    let transport = if a.transporteurs.is_empty() {
        "aucun".to_string()
    } else {
        a.transporteurs.join(", ")
    };
    view! {
        <ul class="voy-liste voy-liste--simple">
            <li class="voy-ligne">{format!("Familles et élèves majeurs : {} compte(s) ; {} responsable(s) sans compte, à appeler.", a.familles_comptes, a.familles_sans_compte)}</li>
            <li class="voy-ligne">{format!("Encadrants : {} compte(s) ; {} sans compte.", a.encadrants_comptes, a.encadrants_sans_compte)}</li>
            <li class="voy-ligne">{if a.cuisine { "Cuisine : la commande de repas sera annulée." } else { "Cuisine : aucune commande envoyée." }}</li>
            <li class="voy-ligne">{format!("Transporteurs : {transport}.")}</li>
        </ul>
        <p>"Message aux familles : « "{a.message_familles.clone()}" »"</p>
        {match deja {
            Some(j) => view! { <Alerte niveau=Niveau::Info titre=format!("Avis envoyés le {j}.")/> }.into_any(),
            None => view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().voyage_annulation_prevenir(id).await.map(|_| "Avis d'annulation envoyés.".to_string())
                }))>"Confirmer et prévenir"</Bouton>
            }.into_any(),
        }}
    }
}
