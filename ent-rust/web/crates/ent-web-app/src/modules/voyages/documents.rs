//! Ordres de mission des adultes et réunion d'information des parents. Aucune règle ici : droits, état de la sortie
//! (autorisée, prête ou en cours), date de réunion antérieure au départ : serveur ; son refus est affiché tel quel.

use ent_types::voyages::SortieDetailDto;
use ent_web_api::{ApiError, ReunionDto};
use ent_web_ui::{Bouton, ChampTexte, Dialogue, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_documents::{
    composer_prise_en_charge, composer_reunion, libelle_document, nom_fichier, ordonner_documents,
    phrase_emission, phrase_reunion, valeur_champ,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Ordres de mission : liste (chaque adulte voit les siens), émission par la direction.
#[component]
pub fn OrdresMission(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let direction = d.acces.autoriser;
    let visible = direction || d.acces.encadrant || d.acces.porteur;
    visible.then(move || {
        let liste = LocalResource::new(move || async move { session::client().voyage_ordres_lister(id).await });
        let prise = RwSignal::new(String::new());
        let erreur = RwSignal::new(None::<String>);
        let ouvert = RwSignal::new(false);
        let telechargement = Ecriture::nouveau(Callback::new(|_| {}));
        view! {
            <section aria-labelledby="voy-ordres">
                <h2 id="voy-ordres" class="vs-section-titre">"Ordres de mission"</h2>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des ordres de mission…"/> }.into_any(),
                    Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(docs)) => {
                        let n = docs.len();
                        let lignes = ordonner_documents(docs);
                        view! {
                            {if lignes.is_empty() {
                                view! { <p class="texte-attenue">"Aucun ordre de mission émis pour le moment."</p> }.into_any()
                            } else {
                                view! {
                                    <ul class="voy-liste voy-liste--simple">
                                        {lignes.into_iter().map(|l| {
                                            let did = l.document.id;
                                            let nom = nom_fichier(&l.document.nom);
                                            let texte = libelle_document(&l);
                                            let acc = format!("Télécharger : {texte}");
                                            view! {
                                                <li class="voy-ligne">
                                                    <span>{texte}</span>
                                                    <Bouton variante=Variante::Secondaire en_cours=telechargement.en_cours libelle_accessible=acc
                                                        on_click=Callback::new(move |_| {
                                                            let nom = nom.clone();
                                                            telechargement.lancer(async move {
                                                                let octets = session::client().voyage_ordre_lire(id, did).await?;
                                                                enregistrer_telechargement(&nom, "application/pdf", &octets)
                                                                    .map_err(ApiError::Decodage)?;
                                                                Ok("Document enregistré.".to_string())
                                                            })
                                                        })>"Télécharger"</Bouton>
                                                </li>
                                            }
                                        }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                            {direction.then(move || view! {
                                <ChampTexte id="voy-ordres-frais" libelle="Prise en charge des frais (facultatif)" valeur=prise/>
                                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                                <div class="voy-actions">
                                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| match composer_prise_en_charge(&prise.get_untracked()) {
                                            Err(m) => erreur.set(Some(m)),
                                            Ok(_) => { erreur.set(None); ouvert.set(true); }
                                        })>{if n == 0 { "Émettre les ordres de mission…" } else { "Réémettre les ordres de mission…" }}</Bouton>
                                </div>
                                <Dialogue ouvert=ouvert titre="Émettre les ordres de mission" id="voy-ordres-dialogue">
                                    <p>{phrase_emission(n)}</p>
                                    <div class="voy-actions">
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| {
                                                let Ok(frais) = composer_prise_en_charge(&prise.get_untracked()) else { return };
                                                ouvert.set(false);
                                                ecriture.lancer(async move {
                                                    session::client().voyage_ordres_emettre(id, frais.as_deref()).await?;
                                                    liste.refetch();
                                                    Ok("Ordres de mission émis.".to_string())
                                                })
                                            })>"Confirmer l'émission"</Bouton>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                                    </div>
                                </Dialogue>
                            })}
                        }.into_any()
                    }
                }}
                <p aria-live="polite" class="texte-attenue">{move || telechargement.erreur.get().unwrap_or_default()}</p>
            </section>
        }
    })
}

/// Réunion d'information des parents : lecture pour qui suit la sortie, planification par le porteur et la direction.
#[component]
pub fn Reunion(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let peut_planifier = d.acces.porteur || d.acces.valider;
    let visible = peut_planifier || d.acces.encadrant || d.acces.participants;
    visible.then(move || {
        let etat = LocalResource::new(move || async move { session::client().voyage_reunion(id).await });
        view! {
            <section aria-labelledby="voy-reunion">
                <h2 id="voy-reunion" class="vs-section-titre">"Réunion d'information des parents"</h2>
                {move || match etat.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement de la réunion…"/> }.into_any(),
                    Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                    Some(Ok(r)) => view! { <ContenuReunion id=id r=r peut=peut_planifier ecriture=ecriture etat=etat/> }.into_any(),
                }}
            </section>
        }
    })
}

#[component]
fn ContenuReunion(
    id: Uuid,
    r: Option<ReunionDto>,
    peut: bool,
    ecriture: Ecriture,
    etat: LocalResource<Result<Option<ReunionDto>, ApiError>>,
) -> impl IntoView {
    let quand = RwSignal::new(
        r.as_ref()
            .map(|x| valeur_champ(x.planifiee_le))
            .unwrap_or_default(),
    );
    let lieu = RwSignal::new(r.as_ref().map(|x| x.lieu.clone()).unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let deja = r.is_some();
    view! {
        {match &r {
            Some(x) => view! { <p>{phrase_reunion(x)}</p> }.into_any(),
            None => view! { <p class="texte-attenue">"Aucune réunion planifiée."</p> }.into_any(),
        }}
        {peut.then(|| view! {
            <ChampTexte id="voy-reunion-quand" libelle="Date et heure" valeur=quand genre="datetime-local" requis=true/>
            <ChampTexte id="voy-reunion-lieu" libelle="Lieu" valeur=lieu requis=true/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| match composer_reunion(&quand.get_untracked(), &lieu.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok((q, l)) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().voyage_reunion_planifier(id, q, &l).await?;
                                etat.refetch();
                                Ok("Réunion enregistrée.".to_string())
                            })
                        }
                    })>{if deja { "Déplacer la réunion" } else { "Planifier la réunion" }}</Bouton>
            </div>
        })}
    }
}
