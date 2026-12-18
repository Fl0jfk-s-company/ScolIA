//! Choix d'un élève ou d'un personnel par recherche (au moins 2 caractères), commun aux écrans d'orientation.

use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::session;

/// Recherche d'élèves ; `choisi` reçoit l'identifiant et le libellé de l'élève retenu.
#[component]
pub fn ChoixEleve(id: String, choisi: RwSignal<Option<(Uuid, String)>>) -> impl IntoView {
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
            match session::client().messagerie_chercher_eleves(&t).await {
                Ok(l) => {
                    if l.is_empty() {
                        message.set(Some("Aucun élève ne correspond.".into()));
                    }
                    trouves.set(
                        l.into_iter()
                            .map(|e| {
                                let c = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                                (e.id, format!("{} {}{c}", e.nom, e.prenom))
                            })
                            .collect(),
                    );
                }
                Err(e) => message.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <ChampTexte id=format!("{id}-q") libelle="Rechercher un élève (nom, prénom ou classe)" valeur=q genre="search"/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Rechercher"</Bouton>
        </div>
        {move || message.get().map(|m| view! { <p role="status">{m}</p> })}
        {move || choisi.get().map(|(_, l)| view! { <p>"Élève retenu : " <strong>{l}</strong></p> })}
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

/// Recherche d'un personnel ; `choisi` reçoit l'identifiant de compte et le libellé.
#[component]
pub fn ChoixPersonnel(id: String, choisi: RwSignal<Option<(Uuid, String)>>) -> impl IntoView {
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
            match session::client().chercher_personnel(&t).await {
                Ok(l) => {
                    if l.is_empty() {
                        message.set(Some("Aucun personnel ne correspond.".into()));
                    }
                    trouves.set(l.into_iter().map(|p| (p.user_id, p.label)).collect());
                }
                Err(e) => message.set(Some(e.to_string())),
            }
        });
    };
    view! {
        <ChampTexte id=format!("{id}-q") libelle="Rechercher un personnel (nom)" valeur=q genre="search"/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>"Rechercher"</Bouton>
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
