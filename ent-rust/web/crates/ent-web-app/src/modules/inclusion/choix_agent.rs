//! Recherche d'un membre du personnel par son nom dans l'annuaire : `choisi` reçoit l'identifiant d'**agent**
//! (et non de compte). Sert aux accompagnants, référents, tuteurs et coordonnateurs.

use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub fn ChoixAgent(id: String, choisi: RwSignal<Option<(Uuid, String)>>) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let message = RwSignal::new(None::<String>);
    let chercher = move |_| {
        let t = q.get_untracked();
        if t.trim().chars().count() < 2 {
            message.set(Some("Saisissez au moins 2 caractères.".into()));
            return;
        }
        message.set(None);
        spawn_local(async move {
            match session::client().annuaire_personnel(&t, "actif").await {
                Ok(l) => {
                    if l.is_empty() {
                        message.set(Some("Aucun personnel ne correspond.".into()));
                    }
                    trouves.set(
                        l.into_iter()
                            .take(20)
                            .map(|a| {
                                let f = a
                                    .fonction_libelle
                                    .map(|f| format!(" ({f})"))
                                    .unwrap_or_default();
                                (a.agent_id, format!("{}{f}", a.nom_affiche))
                            })
                            .collect(),
                    );
                }
                Err(e) => message.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <ChampTexte id=format!("{id}-q") libelle="Rechercher un membre du personnel (nom)" valeur=q genre="search"/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Chercher le personnel"</Bouton>
        </div>
        {move || message.get().map(|m| view! { <p role="status">{m}</p> })}
        {move || choisi.get().map(|(_, l)| view! { <p>"Retenu : " <strong>{l}</strong></p> })}
        {move || trouves.get().into_iter().map(|(i, l)| {
            let l2 = l.clone();
            view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    choisi.set(Some((i, l2.clone())));
                    trouves.set(Vec::new());
                })>{l}</Bouton> " "
            }
        }).collect_view()}
    }
}
