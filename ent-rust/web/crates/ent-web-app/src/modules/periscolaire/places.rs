//! PS7 : places réservées et délai de réponse de la liste d'attente. PS6 : sommes à facturer et heures des intervenants.

use chrono::Datelike;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Places que la direction garde pour elle sur une activité (aucun motif affiché aux familles).
#[component]
pub(super) fn PlacesReservees(
    activite: Uuid,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let actuel = LocalResource::new(move || {
        version.get();
        async move {
            session::client()
                .periscolaire_places_reservees(activite)
                .await
        }
    });
    view! {
        {move || actuel.get().and_then(Result::ok).map(|v| {
            let nombre = RwSignal::new(v["reservees"].as_i64().unwrap_or(0).to_string());
            let enregistrer = Callback::new(move |_| {
                let n = nombre.get_untracked().trim().parse::<i64>().unwrap_or(-1);
                ecriture.lancer(async move {
                    session::client().periscolaire_reserver_places(activite, n).await?;
                    Ok("Places réservées enregistrées.".to_string())
                });
            });
            let prises = v["utilisees"].as_i64().unwrap_or(0);
            view! {
                <details class="per-carte">
                    <summary>"Places réservées par la direction"</summary>
                    <p class="texte-attenue">{format!("{prises} place(s) réservée(s) déjà attribuée(s).")}</p>
                    <ChampTexte id="per-reservees" libelle="Nombre de places réservées" valeur=nombre genre="number"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                </details>
            }
        })}
    }
}

/// Délai de réponse pour une place libérée (0 : attribuée d'office).
#[component]
pub(super) fn ReglageAttente() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let actuel =
        LocalResource::new(|| async { session::client().periscolaire_delai_attente().await });
    view! {
        {move || actuel.get().and_then(Result::ok).map(|d| {
            let jours = RwSignal::new(d.to_string());
            let enregistrer = Callback::new(move |_| {
                let Some(n) = jours.get_untracked().trim().parse::<i64>().ok().filter(|n| (0..=30).contains(n)) else {
                    ecriture.erreur.set(Some("Indiquez un nombre de jours entre 0 et 30.".into()));
                    return;
                };
                ecriture.lancer(async move {
                    session::client().periscolaire_regler_delai_attente(n).await?;
                    Ok("Réglage enregistré.".to_string())
                });
            });
            view! {
                <details class="per-carte">
                    <summary>"Liste d'attente : place libérée"</summary>
                    <ChampTexte id="per-delai" libelle="Jours laissés à la famille pour la prendre (0 : attribuée d'office)" valeur=jours genre="number"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                    <RetourEcriture ecriture=ecriture/>
                </details>
            }
        })}
    }
}

/// Sommes à facturer (à comparer avec l'ancien système) et heures tenues, depuis le début de l'année scolaire.
#[component]
pub(super) fn ArgentEtHeures() -> impl IntoView {
    let j = aujourdhui();
    let annee = if j.month() >= 9 {
        j.year()
    } else {
        j.year() - 1
    };
    let du = chrono::NaiveDate::from_ymd_opt(annee, 9, 1).unwrap_or(j);
    let factures = LocalResource::new(move || async move {
        session::client().periscolaire_etat_facturation(du, j).await
    });
    let heures =
        LocalResource::new(
            move || async move { session::client().periscolaire_heures(du, j).await },
        );
    view! {
        <details class="per-carte">
            <summary>"Sommes à facturer et heures des intervenants depuis septembre"</summary>
            {move || factures.get().map(|r| match r {
                Err(e) => view! { <p class="champ-erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
                Ok(l) if l.is_empty() => view! { <p class="texte-attenue">"Aucune somme à facturer depuis septembre."</p> }.into_any(),
                Ok(l) => view! {
                <ul class="per-liste">
                    {l.into_iter().map(|x| {
                        let total = x["total_centimes"].as_i64().unwrap_or(0);
                        let mois = x["mois"].as_str().unwrap_or_default().get(..7).unwrap_or_default().to_string();
                        view! { <li class="per-ligne">{format!(
                            "{mois} · {} : {},{:02} € ({} ligne(s), {} annulée(s))",
                            x["activite"].as_str().unwrap_or_default(), total / 100, total % 100,
                            x["lignes"].as_i64().unwrap_or(0), x["annulees"].as_i64().unwrap_or(0))}</li> }
                    }).collect_view()}
                </ul>
                }.into_any(),
            })}
            {move || heures.get().map(|r| match r {
                Err(e) => view! { <p class="champ-erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
                Ok(l) if l.is_empty() => view! { <p class="texte-attenue">"Aucune séance tenue depuis septembre."</p> }.into_any(),
                Ok(l) => view! {
                <ul class="per-liste">
                    {l.into_iter().map(|x| {
                        let m = x["minutes"].as_i64().unwrap_or(0);
                        view! { <li class="per-ligne">{format!(
                            "{} : {} h {:02} ({} séance(s))",
                            x["nom"].as_str().unwrap_or_default(), m / 60, m % 60, x["seances"].as_i64().unwrap_or(0))}</li> }
                    }).collect_view()}
                </ul>
                }.into_any(),
            })}
        </details>
    }
}
