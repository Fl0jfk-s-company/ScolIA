//! Candidature des familles (lot V14a) : sorties dont les inscriptions sont ouvertes, choix de l'enfant, candidature
//! ou retrait. L'écran n'ajoute aucune règle (droit de la famille, places, ordre, tirage : serveur). La candidature
//! n'est pas une inscription : les places sont attribuées plus tard par l'établissement.

use ent_types::voyages::InscriptionOuverteDto;
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_destination, periode};
use super::modele_inscription::libelle_critere;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Section affichée en tête de la vue famille ; rien si aucune inscription n'est ouverte.
#[component]
pub fn InscriptionsOuvertes() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().voyages_inscriptions_ouvertes().await });
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        {move || match (liste.get(), enfants.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=2 libelle="Chargement des inscriptions…"/> }.into_any(),
            (Some(Ok(l)), Some(Ok(e))) if !l.is_empty() && !e.is_empty() => {
                let options: Vec<(String, String)> = e.iter().map(|x| (x.id.to_string(), x.prenom.clone())).collect();
                let premier = options.first().map(|o| o.0.clone()).unwrap_or_default();
                let choix = RwSignal::new(premier);
                view! {
                    <section aria-labelledby="voy-cand">
                        <h2 id="voy-cand" class="vs-section-titre">"Inscriptions ouvertes"</h2>
                        <Alerte niveau=Niveau::Info titre="Une candidature ne garantit pas une place : l'établissement attribue les places ensuite.".to_string()/>
                        <RetourEcriture ecriture=ecriture/>
                        <Selection id="voy-cand-enfant" libelle="Pour quel enfant ?" valeur=choix options=options/>
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|o| view! { <Ligne o=o choix=choix ecriture=ecriture/> }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Ligne(o: InscriptionOuverteDto, choix: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let id = o.sortie_id;
    let critere = match o.critere_libelle.as_deref().filter(|l| !l.is_empty()) {
        Some(l) => format!("{} : {l}", libelle_critere(&o.critere)),
        None => libelle_critere(&o.critere).to_string(),
    };
    let lieu = o
        .destination_libelle
        .clone()
        .unwrap_or_else(|| libelle_destination("").to_string());
    let eleve = move || Uuid::parse_str(&choix.get_untracked()).ok();
    let ferme = o.ferme;
    view! {
        <li class="voy-ligne">
            <span>{format!("{} · {} · {} · {}", o.titre, periode(o.debut, o.fin), lieu, critere)}</span>
            {if ferme {
                view! { <span class="texte-attenue">"Candidatures closes"</span> }.into_any()
            } else {
                view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        if let Some(e) = eleve() {
                            ecriture.lancer(async move {
                                session::client().voyage_candidater(id, e).await?;
                                Ok("Candidature enregistrée.".to_string())
                            })
                        }
                    })>"Candidater"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        if let Some(e) = eleve() {
                            ecriture.lancer(async move {
                                session::client().voyage_candidature_retirer(id, e).await?;
                                Ok("Candidature retirée.".to_string())
                            })
                        }
                    })>"Retirer la candidature"</Bouton>
                }.into_any()
            }}
        </li>
    }
}
