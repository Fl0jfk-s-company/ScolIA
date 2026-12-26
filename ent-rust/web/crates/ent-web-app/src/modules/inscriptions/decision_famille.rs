//! La décision vue par la famille : ce que l'établissement a publié, et la réponse à la place proposée.
//!
//! Le serveur ne renvoie que ce qui concerne ce dossier : jamais le motif interne, les avis ou les
//! autres candidats. Tant que la famille n'a pas accepté, l'inscription ne peut pas être validée.

use ent_web_api::types_inscriptions_decisions::{DecisionFamilleDto, ReponsePropositionBody};
use ent_web_api::ClientPreinscription;
use ent_web_ui::{Alerte, Bouton, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele_decisions::libelle_sens;

#[component]
pub fn DecisionFamille(
    client: RwSignal<ClientPreinscription>,
    dossier: Uuid,
    apres: Callback<()>,
) -> impl IntoView {
    let decision = LocalResource::new(move || {
        let c = client.get();
        async move { c.decision_famille(dossier).await }
    });
    move || {
        match decision.get() {
        // Une lecture en échec n'ajoute rien au dossier : le reste de la page garde son message.
        Some(Ok(d)) if d.publiee => view! {
            <Contenu client=client dossier=dossier d=d apres=Callback::new(move |_| { decision.refetch(); apres.run(()); })/>
        }
        .into_any(),
        _ => ().into_any(),
    }
    }
}

#[component]
fn Contenu(
    client: RwSignal<ClientPreinscription>,
    dossier: Uuid,
    d: DecisionFamilleDto,
    apres: Callback<()>,
) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    // Une place déclinée est perdue : la personne le confirme.
    let refus_a_confirmer = RwSignal::new(false);
    let repondre = Callback::new(move |reponse: &'static str| {
        en_cours.set(true);
        erreur.set(None);
        let c = client.get_untracked();
        spawn_local(async move {
            let b = ReponsePropositionBody {
                reponse: reponse.into(),
            };
            let r = c.repondre_proposition(dossier, &b).await;
            en_cours.set(false);
            match r {
                Ok(_) => apres.run(()),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    let peut_repondre = d.actions.iter().any(|a| a == "repondre");
    let avant = d
        .proposition
        .as_ref()
        .and_then(|p| p.repondre_avant)
        .map(|j| format!("Réponse attendue avant le {}.", j.format("%d/%m/%Y")));
    let statut = d.proposition.as_ref().map(|p| p.statut.clone());
    view! {
        <section class="pile carte" aria-labelledby="pi-decision">
            <h3 id="pi-decision">"Décision de l'établissement"</h3>
            <p><strong>{d.sens.as_deref().map(libelle_sens)}</strong>{d.offre.clone().map(|o| format!(" : {o}"))}</p>
            {d.motif_communique.clone().map(|m| view! { <p>{m}</p> })}
            {d.reserve.clone().map(|r| view! { <p>{format!("Sous réserve : {r}")}</p> })}
            {d.position_attente.map(|p| view! { <p>{format!("Votre position sur la liste d'attente : {p}.")}</p> })}
            {(!d.conditions.is_empty()).then(|| view! {
                <ul class="liste" aria-label="Conditions de confirmation">
                    {d.conditions.iter().map(|c| view! {
                        <li>{format!("{} : {}", c.libelle, if c.remplie { "fait" } else { "à faire" })}</li>
                    }).collect_view()}
                </ul>
            })}
            {(statut.as_deref() == Some("acceptee")).then(|| view! { <Alerte niveau=Niveau::Succes titre="Vous avez accepté la place."/> })}
            {(statut.as_deref() == Some("declinee")).then(|| view! { <p>"Vous avez décliné la place."</p> })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {peut_repondre.then(|| view! {
                {avant.map(|a| view! { <p>{a}</p> })}
                <Bouton variante=Variante::Primaire en_cours=en_cours on_click=Callback::new(move |_| repondre.run("acceptee"))>"J'accepte la place"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| {
                    if refus_a_confirmer.get_untracked() {
                        repondre.run("declinee");
                    } else {
                        refus_a_confirmer.set(true);
                    }
                })>
                    {move || if refus_a_confirmer.get() { "Confirmer : je renonce à la place" } else { "Je refuse la place" }}
                </Bouton>
            })}
        </section>
    }
}
