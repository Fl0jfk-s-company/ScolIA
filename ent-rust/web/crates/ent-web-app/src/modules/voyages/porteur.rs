//! Responsable d'une sortie : la direction la crée pour un professeur ou en change le porteur.

use ent_types::voyages::SortieDetailDto;
use ent_web_ui::{Bouton, Selection, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Liste du personnel ; `vide` est le premier choix.
#[component]
pub fn ChoixResponsable(
    valeur: RwSignal<String>,
    vide: &'static str,
    id: &'static str,
) -> impl IntoView {
    let agents = LocalResource::new(|| async { session::client().agents_pour_encadrement().await });
    view! {
        {move || match agents.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement du personnel…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), vide.to_string())];
                options.extend(l.into_iter().map(|a| (a.agent_id.to_string(), a.nom_affiche)));
                view! { <Selection id=id libelle="Responsable de la sortie" valeur=valeur options=options/> }.into_any()
            }
        }}
    }
}

/// Sur la fiche : changer le responsable (droit « porteur »).
#[component]
pub fn Porteur(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = d.sortie.id;
    let termine = matches!(d.sortie.etat.as_str(), "refusee" | "annulee" | "close");
    let agent = RwSignal::new(String::new());
    view! {
        {move || (!termine && moteur.get().a("voyages.porteur")).then(|| view! {
            <details class="voy-registre">
                <summary>"Changer le responsable"</summary>
                <ChoixResponsable valeur=agent vide="Choisir…" id="voy-porteur"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(a) = Uuid::parse_str(&agent.get_untracked()) else {
                        ecriture.erreur.set(Some("Choisissez le nouveau responsable.".into()));
                        return;
                    };
                    ecriture.lancer(async move {
                        session::client().voyage_changer_porteur(id, a).await?;
                        Ok("Responsable changé.".to_string())
                    });
                })>"Confirmer le changement"</Bouton>
            </details>
        })}
    }
}
