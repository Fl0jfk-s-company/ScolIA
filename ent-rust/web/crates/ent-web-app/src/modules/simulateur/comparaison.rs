//! Deux ou trois scénarios côte à côte.

use ent_types::simulateur::{SimScenarioDto, SimScenarioResume};
use ent_web_ui::{Bouton, Case, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_rang, phrase_ecart};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn Comparer(liste: Vec<SimScenarioResume>) -> impl IntoView {
    let cases: Vec<(Uuid, String, RwSignal<bool>)> = liste
        .into_iter()
        .filter(|s| !s.archive)
        .map(|s| (s.id, s.libelle, RwSignal::new(false)))
        .collect();
    let cochees = StoredValue::new(cases.clone());
    let resultat = RwSignal::new(Vec::<SimScenarioDto>::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let choisis = move || -> Vec<Uuid> {
        cochees.with_value(|l| l.iter().filter(|x| x.2.get()).map(|x| x.0).collect())
    };
    let comparer = move |_| {
        let ids = choisis();
        ecriture.lancer(async move {
            resultat.set(session::client().simulateur_comparer(&ids).await?);
            Ok("Comparaison prête.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="sim-comparer">
            <h2 id="sim-comparer">"Comparer"</h2>
            <fieldset class="pile">
                <legend>"Deux ou trois scénarios"</legend>
                {cases.into_iter().enumerate().map(|(i, (_, nom, coche))| view! {
                    <Case id=format!("sim-comparer-{i}") libelle=nom coche=coche/>
                }).collect_view()}
            </fieldset>
            <div class="ui-barre-action">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || !(2..=3).contains(&choisis().len()))
                    on_click=Callback::new(comparer)>"Comparer"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
            {move || {
                let l = resultat.get();
                (!l.is_empty()).then(|| {
                    let rangs = l.iter().map(|s| s.annees.len()).max().unwrap_or(0) as u32;
                    view! {
                        <div class="ui-tableau-defile">
                            <table class="ui-tableau">
                                <caption>"Élèves (divisions) et écart avec le départ"</caption>
                                <thead><tr>
                                    <th scope="col">"Année"</th>
                                    {l.iter().map(|s| view! { <th scope="col">{s.resume.libelle.clone()}</th> }).collect_view()}
                                </tr></thead>
                                <tbody>
                                    {(0..rangs).map(|r| view! {
                                        <tr>
                                            <th scope="row">{libelle_rang(r)}</th>
                                            {l.iter().map(|s| {
                                                let texte = s.annees.get(r as usize).map(|a| {
                                                    let base = format!("{} ({})", a.total.effectif, a.total.divisions);
                                                    if r == 0 { base } else { format!("{base} · {}", phrase_ecart(a)) }
                                                });
                                                view! { <td>{texte}</td> }
                                            }).collect_view()}
                                        </tr>
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                    }
                })
            }}
        </section>
    }
}
