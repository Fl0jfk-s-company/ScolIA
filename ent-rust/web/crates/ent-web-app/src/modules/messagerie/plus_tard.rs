//! Sous la réponse : garder le texte en brouillon, ou le faire partir à une date choisie (heure de Paris).

use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::valider_message;
use crate::modules::postbac::modele::creneau_paris_vers_utc;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn PlusTard(
    fil_id: Signal<Option<Uuid>>,
    corps: RwSignal<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    // La programmation est réservée au personnel ; chacun peut garder un brouillon.
    let droits = use_droits();
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let saisie = move || {
        let f = fil_id.get_untracked()?;
        match valider_message(&corps.get_untracked()) {
            Ok(t) => {
                erreur.set(None);
                Some((f, t))
            }
            Err(m) => {
                erreur.set(Some(m));
                None
            }
        }
    };
    let garder = Callback::new(move |_: ()| {
        if let Some((f, t)) = saisie() {
            ecriture.lancer(async move {
                session::client()
                    .enregistrer_brouillon_reponse(f, &t)
                    .await?;
                corps.set(String::new());
                Ok("Gardé dans vos brouillons.".to_string())
            });
        }
    });
    let programmer = Callback::new(move |_: ()| {
        let Some(quand) = creneau_paris_vers_utc(&date.get_untracked()) else {
            erreur.set(Some("Choisissez la date et l'heure de l'envoi.".into()));
            return;
        };
        if let Some((f, t)) = saisie() {
            ecriture.lancer(async move {
                session::client().repondre_plus_tard(f, &t, quand).await?;
                corps.set(String::new());
                date.set(String::new());
                Ok("L'envoi est programmé.".to_string())
            });
        }
    });
    view! {
        <details class="msg-plus-tard">
            <summary>{move || if droits.get().messagerie_personnel { "Envoyer plus tard ou garder en brouillon" } else { "Garder en brouillon" }}</summary>
            <Show when=move || droits.get().messagerie_personnel>
                <ChampTexte id="msg-programme-le" libelle="Faire partir le (heure de Paris)" valeur=date genre="datetime-local" desactive=occupe/>
            </Show>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=garder>"Garder en brouillon"</Bouton>
                <Show when=move || droits.get().messagerie_personnel>
                    <Bouton variante=Variante::Secondaire en_cours=occupe on_click=programmer>"Programmer l'envoi"</Bouton>
                </Show>
            </div>
        </details>
    }
}
