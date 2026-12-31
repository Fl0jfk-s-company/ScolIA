//! Pendant la sortie : événements de terrain (point de situation, retard de retour, incidents) et alerte « non remis ».
//! L'écran n'ajoute aucune règle (droit, état de la sortie, heure de retour retenue, seuil d'alerte : serveur). Rien n'est
//! envoyé aux familles ; « proposer un avis » le soumet seulement à la direction.

use ent_types::voyages::SortieDetailDto;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, ZoneTexte};
use leptos::prelude::*;

use super::modele_terrain::{composer_terrain, ligne_terrain, phrase_alerte, TYPES_TERRAIN};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Section « Pendant la sortie » : sortie en cours, pour qui suit la sortie (porteur, encadrant, validation).
#[component]
pub fn Terrain(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible =
        d.sortie.etat == "en_cours" && (d.acces.porteur || d.acces.encadrant || d.acces.valider);
    visible.then(move || {
        let liste = LocalResource::new(move || async move { session::client().voyage_terrain(id).await });
        let alerte = LocalResource::new(move || async move { session::client().voyage_alerte_remise(id).await });
        let type_ = RwSignal::new("point_situation".to_string());
        let moteur = use_droits_moteur();
        let texte = RwSignal::new(String::new());
        let heure = RwSignal::new(String::new());
        let avis = RwSignal::new(false);
        let erreur = RwSignal::new(None::<String>);
        let options: Vec<(String, String)> =
            TYPES_TERRAIN.iter().map(|(c, l)| ((*c).to_string(), (*l).to_string())).collect();
        view! {
            <section aria-labelledby="voy-terrain">
                <h2 id="voy-terrain" class="vs-section-titre">"Pendant la sortie"</h2>
                {move || match alerte.get() {
                    Some(Ok(a)) => {
                        let niveau = if a.en_alerte { Niveau::Erreur } else { Niveau::Info };
                        view! { <Alerte niveau=niveau titre=phrase_alerte(&a)/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <Selection id="voy-terrain-type" libelle="Type d'événement" valeur=type_ options=options/>
                {move || (type_.get() == "retard_retour").then(|| view! {
                    <ChampTexte id="voy-terrain-heure" libelle="Nouvelle heure de retour" valeur=heure genre="datetime-local"/>
                })}
                <ZoneTexte id="voy-terrain-texte" libelle="Ce qui se passe" valeur=texte/>
                {move || (type_.get() != "incident_grave").then(|| view! {
                    <Case id="voy-terrain-avis" libelle="Proposer un avis aux familles à la direction (rien n'est envoyé sans sa décision)" coche=avis/>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <div class="voy-actions">
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match composer_terrain(&type_.get_untracked(), &texte.get_untracked(), &heure.get_untracked(), avis.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(saisie) => {
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session::client().voyage_terrain_declarer(id, &saisie).await?;
                                    Ok("Événement enregistré.".to_string())
                                })
                            }
                        }
                    })>"Enregistrer l'événement"</Bouton>
                </div>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des événements…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun événement pour le moment."</p> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.iter().map(|t| {
                                let terrain = t.id;
                                let envoyable = t.avis_familles_le.is_none() && matches!(t.type_.as_str(), "retard_retour" | "incident_transport");
                                view! {
                                    <li class="voy-ligne">
                                        <span>{ligne_terrain(t)}</span>
                                        {move || (envoyable && moteur.get().a("voyages.valider")).then(|| view! {
                                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().voyage_terrain_avis(id, terrain).await?;
                                                    Ok("Familles prévenues.".to_string())
                                                })
                                            })>"Prévenir les familles"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
        }
    })
}
