//! **Élèves « hors IA »** (R-CH31, PA-06), section des réglages de l'assistant (`ia.parametrer`) : poser et lever la marque.
//! Un élève marqué n'est jamais transmis à un modèle ; l'ENT, lui, ne change pas pour lui.

use ent_web_api::ia_types::{ExclusionIaBody, ExclusionIaDto};
use ent_web_api::FiltreListeEleves;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{demandeur_lisible, phrase_proteges};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const MAX_RESULTATS: usize = 20;

type Resultats = Option<Result<Vec<(Uuid, String)>, String>>;

#[component]
pub fn ElevesHorsIa() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let marques = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().ia_exclusions().await }
    });
    let recherche = RwSignal::new(String::new());
    let resultats: RwSignal<Resultats> = RwSignal::new(None);
    let demandeur = RwSignal::new("responsable".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        resultats.set(None);
        version.update(|v| *v += 1);
    }));

    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = recherche.get_untracked().trim().to_string();
        if q.chars().count() < 2 {
            resultats.set(Some(Err("Saisissez au moins deux lettres.".to_string())));
            return;
        }
        leptos::task::spawn_local(async move {
            let filtre = FiltreListeEleves {
                q,
                statut: "actif".into(),
                limite: MAX_RESULTATS as u32,
                ..FiltreListeEleves::default()
            };
            let r = match session::client().eleves_liste(&filtre).await {
                Ok(l) => Ok(l
                    .eleves
                    .into_iter()
                    .take(MAX_RESULTATS)
                    .map(|e| {
                        let classe = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                        (e.id, format!("{} {}{classe}", e.prenom, e.nom))
                    })
                    .collect()),
                Err(e) => Err(message_echec(e)),
            };
            resultats.set(Some(r));
        });
    };

    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-hors">
            <h2 id="ia-hors">"Élèves « hors IA »"</h2>
            <p>"Une demande qui nomme un de ces élèves, ou une conversation qui lui est rattachée, n'est jamais transmise à l'assistant. À poser sur demande de la famille, de l'élève majeur ou de l'établissement."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match marques.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des élèves hors IA…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| marques.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.eleves.is_empty() && l.proteges == 0 => view! {
                    <EtatVide titre="Aucun élève hors IA" message="Cherchez un élève ci-dessous pour poser la marque."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.eleves.into_iter().map(|m| view! { <LigneMarque marque=m ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {phrase_proteges(l.proteges).map(|p| view! { <p class="texte-attenue">{p}</p> })}
                }.into_any(),
            }}
            <form on:submit=chercher novalidate=true>
                <ChampTexte id="ia-hors-recherche" libelle="Nom de l'élève à marquer" valeur=recherche/>
                <label class="ui-champ__libelle" for="ia-hors-demandeur">"Demandée par"</label>
                <select id="ia-hors-demandeur" class="ui-champ__saisie"
                    on:change=move |ev| demandeur.set(event_target_value(&ev))>
                    <option value="responsable">"Un responsable légal"</option>
                    <option value="eleve_majeur">"L'élève majeur"</option>
                    <option value="etablissement">"L'établissement"</option>
                </select>
                <Bouton soumettre=true variante=Variante::Secondaire>"Chercher"</Bouton>
            </form>
            {move || resultats.get().map(|r| match r {
                Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                Ok(l) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun élève ne correspond."</p>
                }.into_any(),
                Ok(l) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|(id, nom)| {
                            let poser = move |_| {
                                let b = ExclusionIaBody { demandee_par: demandeur.get_untracked() };
                                ecriture.lancer(async move {
                                    session::client()
                                        .ia_exclusion_poser(id, &b)
                                        .await
                                        .map(|()| "Élève marqué « hors IA ».".to_string())
                                });
                            };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">{nom}</div>
                                    <Bouton variante=Variante::Primaire
                                        en_cours=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(poser)>
                                        "Marquer hors IA"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            })}
        </section>
    }
}

/// Une marque ouverte ; la levée se confirme (elle rouvre l'envoi de cet élève au modèle).
#[component]
fn LigneMarque(marque: ExclusionIaDto, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let id = marque.eleve_id;
    let classe = marque.classe.map(|c| format!(" ({c})")).unwrap_or_default();
    let nom = format!("{} {}{classe}", marque.prenom, marque.nom);
    let detail = format!(
        "{}, le {}",
        demandeur_lisible(&marque.demandee_par),
        crate::noyau::temps::a_paris(marque.posee_le).format("%d/%m/%Y")
    );
    let lever = move |_| {
        if !confirmer.get_untracked() {
            confirmer.set(true);
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .ia_exclusion_lever(id)
                .await
                .map(|()| "Marque « hors IA » levée.".to_string())
        });
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span>{nom}</span>
                <span class="texte-attenue">{detail}</span>
            </div>
            <Bouton variante=Variante::Secondaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(lever)>
                {move || if confirmer.get() { "Confirmer la levée" } else { "Lever la marque" }}
            </Bouton>
        </li>
    }
}
