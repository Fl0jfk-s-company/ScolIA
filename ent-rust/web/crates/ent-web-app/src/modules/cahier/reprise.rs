//! Lot C1 : ce que la reprise de l'ancien cahier n'a pas pu rattacher (quarantaine), pour la direction.

use ent_web_ui::{Bouton, Taille, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn objet(o: &str) -> &'static str {
    match o {
        "seance_contenu" => "Contenu de séance",
        "travail" => "Travail à faire",
        "remise" => "Copie remise",
        "piece" => "Pièce jointe",
        _ => "Élément",
    }
}

fn raison(r: &str) -> &'static str {
    match r {
        "cours_introuvable" => "cours introuvable",
        "objet_absent" => "élément d'origine absent",
        _ => "non rattaché",
    }
}

/// Rien n'est montré quand il n'y avait rien à reprendre.
#[component]
pub(super) fn Quarantaine() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().cdt_reprise().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    view! {
        {move || match etat.get() {
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/>
            }.into_any(),
            Some(Ok(r)) if r.compteurs.iter().any(|c| c.anciens > 0) => view! {
                <section class="ra-section" aria-labelledby="cdt-reprise">
                    <h2 id="cdt-reprise" class="vs-section-titre">"Reprise de l'ancien cahier"</h2>
                    <ul class="jvs-liste">
                        {r.compteurs.iter().filter(|c| c.anciens > 0).map(|c| view! {
                            <li class="jvs-ligne">{format!(
                                "{} : {} repris sur {}, {} en quarantaine",
                                objet(&c.objet), c.repris, c.anciens, c.quarantaine
                            )}</li>
                        }).collect_view()}
                    </ul>
                    <RetourEcriture ecriture=ecriture/>
                    {r.quarantaine.is_empty().then(|| view! { <p>"Rien à traiter."</p> })}
                    <ul class="jvs-liste">
                        {r.quarantaine.into_iter().map(|q| {
                            let id = q.id;
                            let titre = format!("{} du {} : {}", objet(&q.objet), q.cree_le.format("%d/%m/%Y"), raison(&q.raison));
                            view! {
                                <li class="jvs-ligne">
                                    <span>{titre.clone()}<br/>{q.detail}</span>
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Classer : {titre}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().cdt_reprise_classer(id).await?;
                                            Ok("Ligne classée.".to_string())
                                        }))
                                    >
                                        "Classer"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
