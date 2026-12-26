//! Fiches des personnes (socle 4, lot A2) : recherche (`/web/personnes`) et fiche
//! (`/web/personnes/{id}`) : identité et son historique, coordonnées et vérification par code,
//! préférences, consentements, « ne pas solliciter », fusion de doublons. Le serveur décide de tout.

mod fiche;
mod fusion;
pub mod modele;

pub use fiche::PageFichePersonne;

use ent_types::dossier::PersonneTrouveeDto;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::ecriture::message_echec;
use crate::noyau::session;
use modele::{nb_liens, nom_complet};

#[component]
pub fn PagePersonnes() -> impl IntoView {
    let q = RwSignal::new(String::new());
    let resultats = RwSignal::new(None::<Vec<PersonneTrouveeDto>>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let texte = q.get_untracked().trim().to_string();
        if texte.chars().count() < 2 {
            return erreur.set(Some("Saisissez au moins 2 caractères.".into()));
        }
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client().personnes_rechercher(&texte).await {
                Ok(l) => resultats.set(Some(l)),
                Err(e) => {
                    resultats.set(None);
                    erreur.set(Some(message_echec(e)));
                }
            }
            en_cours.set(false);
        });
    };
    view! {
        <Title text="Fiches des personnes"/>
        <EnTetePage titre="Fiches des personnes".to_string()
            sous_titre="Responsables, contacts et élèves majeurs : leur fiche, avec ou sans compte.".to_string()/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <form class="pile" role="search" on:submit=chercher novalidate>
            <ChampTexte id="personnes-q" libelle="Nom de la personne" valeur=q genre="search" autocomplete="off"/>
            <Bouton soumettre=true en_cours=en_cours>"Rechercher"</Bouton>
        </form>
        {move || resultats.get().map(|l| {
            if l.is_empty() {
                view! { <p class="texte-attenue" role="status">"Aucune personne ne correspond."</p> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|t| {
                            let detail = format!(
                                "{} · {}",
                                if t.personne.a_compte { "avec compte" } else { "sans compte" },
                                nb_liens(t.nb_liens)
                            );
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <a class="ui-liste__titre" href=format!("/web/personnes/{}", t.personne.id)>
                                            {nom_complet(&t.personne)}
                                        </a>
                                        <span class="ui-liste__detail">{detail}</span>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        })}
    }
}
