//! Lien public d'une séance à places (socle 19) : `/web/seance-publique#<jeton>`, sans compte. Le jeton est dans
//! le fragment de l'adresse (jamais envoyé au serveur avec la page) et part dans le corps de la requête. La page
//! ne reçoit rien de nominatif.

use leptos::prelude::*;
use leptos_meta::{Meta, Title};

use ent_web_ui::{Alerte, Niveau, Squelette};

use crate::noyau::session;
use crate::noyau::temps::date_longue;

fn lire_jeton() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        window()
            .location()
            .hash()
            .unwrap_or_default()
            .trim_start_matches('#')
            .to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    String::new()
}

#[component]
pub fn PageSeancePublique() -> impl IntoView {
    // Lu dans le navigateur seulement : le serveur rend le squelette.
    let jeton = RwSignal::new(None::<String>);
    Effect::new(move |_| jeton.set(Some(lire_jeton())));
    let seance = LocalResource::new(move || {
        let j = jeton.get();
        async move {
            match j {
                None => None,
                Some(j) => Some(session::client().seance_publique(&j).await),
            }
        }
    });
    view! {
        <Title text="Séance"/>
        <Meta name="robots" content="noindex"/>
        <Meta name="referrer" content="no-referrer"/>
        <main class="page-publique pile">
            {move || match seance.get().flatten() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la séance…"/> }.into_any(),
                Some(Err(_)) => view! {
                    <Alerte niveau=Niveau::Info titre="Ce lien n'est pas ou n'est plus valable."/>
                }
                .into_any(),
                Some(Ok(s)) => view! {
                    <h1>{s.titre}</h1>
                    {s.description.map(|t| view! { <p style="white-space: pre-wrap">{t}</p> })}
                    <ul>
                        {s.creneaux
                            .into_iter()
                            .map(|c| {
                                let places = match c.places_restantes {
                                    0 => "complet".to_string(),
                                    1 => "1 place restante".to_string(),
                                    n => format!("{n} places restantes"),
                                };
                                view! {
                                    <li>{format!(
                                        "{} · {}–{} — {places}",
                                        date_longue(c.jour),
                                        c.heure_debut.format("%H:%M"),
                                        c.heure_fin.format("%H:%M"),
                                    )}</li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any(),
            }}
        </main>
    }
}
