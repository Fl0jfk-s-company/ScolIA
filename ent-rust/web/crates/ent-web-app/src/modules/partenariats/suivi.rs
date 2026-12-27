//! `/web/partenaire-suivi` : le partenaire saisit son code et voit des nombres, sans session ni aucun nom. Le code
//! n'est jamais mis dans l'adresse.

use ent_types::periscolaire_services::SuiviPartenaireDto;
use ent_web_api::{ApiError, ClientAccueilPublic};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageSuiviPartenaire() -> impl IntoView {
    let requete = use_query_map();
    let code = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<Result<SuiviPartenaireDto, ApiError>>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        // Établissement (`?etab=`, labo seulement).
        let etab = requete
            .with_untracked(|q| q.get("etab"))
            .and_then(|e| e.trim().parse::<Uuid>().ok());
        let client = ClientAccueilPublic {
            base: String::new(),
            etab,
        };
        let jeton = code.get_untracked();
        spawn_local(async move {
            resultat.set(Some(client.suivi_partenaire(&jeton).await));
        });
    };
    view! {
        <Title text="Suivi partenaire"/>
        <main class="page-publique pile">
            <h1>"Suivi de votre offre"</h1>
            <form class="per-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="suivi-code" libelle="Code reçu de l'établissement" valeur=code requis=true/>
                <div><Bouton soumettre=true>"Voir"</Bouton></div>
            </form>
            {move || resultat.get().map(|r| match r {
                Err(_) => view! { <Alerte niveau=Niveau::Erreur titre="Code inconnu ou expiré."/> }.into_any(),
                Ok(s) => view! {
                    <section>
                        <h2>{s.titre}</h2>
                        <p>{format!(
                            "{} inscription(s) validée(s), {} à valider{}.",
                            s.validees, s.a_valider,
                            s.places_max.map(|p| format!(", {p} places")).unwrap_or_default()
                        )}</p>
                        <ul>
                            {s.dates.into_iter().map(|d| view! {
                                <li>{format!(
                                    "{} · {} · {} inscrit(s){}",
                                    date_heure_paris(d.debut), d.titre, d.inscrits,
                                    if d.annulee { " · annulée" } else { "" }
                                )}</li>
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any(),
            })}
        </main>
    }
}
