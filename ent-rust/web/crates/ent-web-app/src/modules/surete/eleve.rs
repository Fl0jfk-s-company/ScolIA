//! Choisir un élève par son nom ou sa classe (recherche du personnel).

use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub(super) fn ChoixEleve(
    id: &'static str,
    choisi: RwSignal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<(Uuid, String)>::new());
    let message = RwSignal::new(None::<String>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        if q.trim().is_empty() {
            return;
        }
        leptos::task::spawn_local(async move {
            match session::client().messagerie_chercher_eleves(&q).await {
                Ok(l) => {
                    message.try_set(l.is_empty().then(|| "Aucun élève trouvé.".to_string()));
                    resultats.try_set(
                        l.into_iter()
                            .map(|e| {
                                let classe =
                                    e.classe.map(|c| format!(" · {c}")).unwrap_or_default();
                                (e.id, format!("{} {}{classe}", e.prenom, e.nom))
                            })
                            .collect(),
                    );
                }
                Err(e) => {
                    message.try_set(Some(e.to_string()));
                }
            }
        });
    };
    view! {
        <div>
            <form class="dis-ligne" role="search" on:submit=chercher>
                <ChampTexte id=format!("{id}-q") libelle="Élève (nom, prénom ou classe)" valeur=texte/>
                <button type="submit" class="ui-btn ui-btn--secondaire">"Chercher"</button>
            </form>
            {move || message.get().map(|m| view! { <p class="texte-attenue" role="status">{m}</p> })}
            <ul class="dis-personnes">
                {move || resultats.get().into_iter().map(|(i, nom)| {
                    let n = nom.clone();
                    view! {
                        <li>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                choisi.set(Some((i, n.clone())));
                                resultats.set(Vec::new());
                            })>{nom}</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || choisi.get().map(|(_, n)| view! { <p><strong>"Élève choisi : "{n}</strong></p> })}
        </div>
    }
}
