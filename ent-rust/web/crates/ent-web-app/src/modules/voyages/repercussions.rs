//! Répercussions du cœur sur la sortie (départ d'un élève, décès, changement de classe) : liste et décision « garder,
//! retirer ou écarter » des tâches du porteur. L'écran n'ajoute aucune règle (droit, états, effets : serveur) ; rien
//! n'est envoyé aux familles.

use ent_types::voyages::{ParticipantDto, SortieDetailDto};
use ent_web_ui::{Bouton, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_repercussions::{a_traiter, ligne, nombre_a_traiter};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Repercussions(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible = d.acces.porteur || d.acces.participants;
    visible.then(move || {
        let liste = LocalResource::new(move || async move { session::client().voyage_repercussions(id).await });
        let participants = LocalResource::new(move || async move { session::client().voyage_participants(id).await });
        view! {
            <section aria-labelledby="voy-repercussions">
                <h2 id="voy-repercussions" class="vs-section-titre">"Changements venus de la scolarité"</h2>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun changement."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let noms: Vec<ParticipantDto> = participants.get().and_then(|p| p.ok()).unwrap_or_default();
                        let n = nombre_a_traiter(&l);
                        view! {
                            {(n > 0).then(|| view! { <p role="status"><strong>{format!("{n} changement(s) à traiter.")}</strong></p> })}
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().map(|r| {
                                    let (rid, texte, tache) = (r.id, ligne(r, &noms), a_traiter(r));
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{texte}</span>
                                            {tache.then(|| view! { <Decisions id=id rid=rid ecriture=ecriture/> })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }}
            </section>
        }
    })
}

#[component]
fn Decisions(id: Uuid, rid: Uuid, ecriture: Ecriture) -> impl IntoView {
    let envoi = move |decision: &'static str, message: &'static str| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client()
                    .voyage_repercussion_decider(id, rid, decision)
                    .await?;
                Ok(message.to_string())
            })
        })
    };
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoi("garder", "Élève gardé sur la liste.")>"Garder"</Bouton>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoi("retirer", "Élève retiré de la liste.")>"Retirer"</Bouton>
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=envoi("ecarter", "Changement écarté.")>"Écarter"</Bouton>
    }
}
