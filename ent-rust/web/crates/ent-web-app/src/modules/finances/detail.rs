//! Détail d'une pièce pour la famille (socle 24, F7) : d'où vient chaque ligne, et la question à la comptabilité.

use ent_web_api::types_finances::{ContestationBody, FactureResumeDto, TotalEnfantDto};
use ent_web_ui::{Bouton, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::euros;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Pieces(factures: Vec<FactureResumeDto>) -> impl IntoView {
    let factures: Vec<_> = factures
        .into_iter()
        .filter(|f| f.statut != "brouillon" && f.statut != "annulee")
        .collect();
    view! {
        <ul class="pile" aria-label="Comprendre ou contester une pièce">
            {factures.into_iter().map(|f| {
                let ouvert = RwSignal::new(false);
                let id = f.id;
                view! {
                    <li>
                        <button type="button" class="ui-btn ui-btn--secondaire" aria-expanded=move || ouvert.get().to_string()
                            on:click=move |_| ouvert.update(|o| *o = !*o)>
                            {format!("Détail de {}", f.numero)}
                        </button>
                        {move || ouvert.get().then(|| view! { <Detail id=id/> })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Detail(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().facture_famille(id).await });
    let message = RwSignal::new(String::new());
    let ligne = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| message.set(String::new())));
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la pièce…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let choix = d.lignes.clone();
                view! {
                    <ul class="pile">
                        {d.lignes.into_iter().map(|l| view! {
                            <li>
                                <p><strong>{l.libelle.clone()}</strong>{l.eleve.clone().map(|e| format!(" ({e})"))}" : "{euros(l.total_centimes)}</p>
                                <p>{l.explication.clone()}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                    <form class="pile" novalidate=true on:submit=move |ev| {
                        ev.prevent_default();
                        let b = ContestationBody {
                            ligne_id: ligne.get_untracked().parse().ok(),
                            message: message.get_untracked(),
                        };
                        ecriture.lancer(async move {
                            session::client().contester(id, &b).await?;
                            Ok("Question envoyée à la comptabilité.".to_string())
                        });
                    }>
                        <label class="ui-champ__libelle" for=format!("fam-ligne-{}", id.simple())>"Votre question porte sur"</label>
                        <select class="ui-champ__controle" id=format!("fam-ligne-{}", id.simple()) on:change=move |e| ligne.set(event_target_value(&e))>
                            <option value="">"Toute la pièce"</option>
                            {choix.into_iter().map(|l| view! { <option value=l.id.to_string()>{l.libelle}</option> }).collect_view()}
                        </select>
                        <label class="ui-champ__libelle" for=format!("fam-msg-{}", id.simple())>"Message"</label>
                        <textarea class="ui-champ__controle" id=format!("fam-msg-{}", id.simple()) maxlength="1000"
                            prop:value=move || message.get() on:input=move |e| message.set(event_target_value(&e))></textarea>
                        <RetourEcriture ecriture=ecriture/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Envoyer à la comptabilité"</Bouton>
                    </form>
                }.into_any()
            }
        }}
    }
}

/// Les questions déjà posées, avec la réponse de la comptabilité.
#[component]
pub fn MesQuestions() -> impl IntoView {
    let lues = LocalResource::new(|| async { session::client().mes_contestations().await });
    view! {
        {move || match lues.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="pile carte" aria-labelledby="fam-questions">
                    <h2 id="fam-questions">"Vos questions à la comptabilité"</h2>
                    <ul class="pile">
                        {l.into_iter().map(|c| view! {
                            <li>
                                <p><strong>{c.numero}</strong>" "{c.ligne}" : "{c.message}</p>
                                <p>{c.reponse.map_or_else(|| "En attente de réponse.".to_string(), |r| format!("Réponse : {r}"))}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Totaux par enfant et par catégorie (FAC-229), ou relevé informatif du parent qui ne paie pas (R-F8).
#[component]
pub fn Totaux(titre: &'static str, lignes: Vec<TotalEnfantDto>) -> impl IntoView {
    (!lignes.is_empty()).then(|| {
        view! {
            <section class="pile carte">
                <h2>{titre}</h2>
                <div class="fin-defilement"><table class="fin-tableau">
                    <caption class="ui-sr">{titre}</caption>
                    <thead><tr><th scope="col">"Enfant"</th><th scope="col">"Année"</th><th scope="col">"Catégorie"</th><th scope="col">"Total"</th></tr></thead>
                    <tbody>
                        {lignes.into_iter().map(|l| view! {
                            <tr>
                                <th scope="row">{l.eleve}</th>
                                <td>{l.annee_scolaire}</td>
                                <td>{l.categorie.replace('_', " ")}</td>
                                <td class="fin-nombre">{euros(l.total_centimes)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table></div>
            </section>
        }
    })
}
