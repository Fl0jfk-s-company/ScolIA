//! Inscription des familles (lot V14a), côté porteur : ouvrir, fermer, attribuer les places, promouvoir
//! le premier de la liste d'attente. L'écran n'ajoute aucune règle (droit, états, ordre : serveur) ; rien n'est
//! envoyé aux familles.

use ent_types::voyages::SortieDetailDto;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele_inscription::{composer_ouverture, phrase_etat, CRITERES};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn Inscription(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    d.acces.porteur.then(move || {
        let etat = LocalResource::new(move || async move { session::client().voyage_inscription(id).await });
        let critere = RwSignal::new("date".to_string());
        let libelle = RwSignal::new(String::new());
        let erreur = RwSignal::new(None::<String>);
        let options: Vec<(String, String)> = CRITERES.iter().map(|(c, l)| ((*c).to_string(), (*l).to_string())).collect();
        view! {
            <section aria-labelledby="voy-inscription">
                <h2 id="voy-inscription" class="vs-section-titre">"Inscription des familles"</h2>
                {move || match etat.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(_)) => view! {
                        <p class="texte-attenue">"Les inscriptions ne sont pas ouvertes pour cette sortie."</p>
                        <Selection id="voy-insc-critere" libelle="Critère d'attribution" valeur=critere options=options.clone()/>
                        {move || (critere.get() == "pedagogique").then(|| view! {
                            <ChampTexte id="voy-insc-libelle" libelle="Critère pédagogique retenu" valeur=libelle/>
                        })}
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <div class="voy-actions">
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                match composer_ouverture(&critere.get_untracked(), &libelle.get_untracked()) {
                                    Err(m) => erreur.set(Some(m)),
                                    Ok(saisie) => {
                                        erreur.set(None);
                                        ecriture.lancer(async move {
                                            session::client().voyage_inscription_ouvrir(id, &saisie).await?;
                                            etat.refetch();
                                            Ok("Inscriptions ouvertes aux familles.".to_string())
                                        })
                                    }
                                }
                            })>"Ouvrir les inscriptions"</Bouton>
                        </div>
                    }.into_any(),
                    Some(Ok(i)) => {
                        let (ferme, attribuee, mode) = (i.ferme, i.attribuee, i.critere.clone());
                        view! {
                            <p role="status">{phrase_etat(&i)}</p>
                            <div class="voy-actions">
                                {(!ferme).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().voyage_inscription_fermer(id).await?;
                                            etat.refetch();
                                            Ok("Candidatures closes.".to_string())
                                        })
                                    })>"Clore les candidatures"</Bouton>
                                })}
                                {(ferme && !attribuee).then(|| {
                                    let m = mode.clone();
                                    view! {
                                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let m = m.clone();
                                            ecriture.lancer(async move {
                                                let r = session::client().voyage_inscription_attribuer(id, &m).await?;
                                                etat.refetch();
                                                Ok(format!("{} retenu(s), {} en liste d'attente.", r.retenus, r.en_liste_attente))
                                            })
                                        })>"Attribuer selon le critère"</Bouton>
                                    }
                                })}
                                {attribuee.then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let p = session::client().voyage_inscription_promouvoir(id).await?;
                                            etat.refetch();
                                            Ok(if p.is_some() { "Premier de la liste d'attente promu." } else { "Personne en liste d'attente." }.to_string())
                                        })
                                    })>"Promouvoir le premier de la liste d'attente"</Bouton>
                                })}
                            </div>
                        }.into_any()
                    }
                }}
            </section>
        }
    })
}
