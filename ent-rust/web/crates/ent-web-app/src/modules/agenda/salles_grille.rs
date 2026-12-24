//! Grille de la semaine d'une salle : cours (matière, classe, professeur selon le réglage), réservations,
//! indisponibilités et créneaux libérés. Une case libre préremplit le formulaire.

use chrono::{Duration, NaiveDate};
use ent_types::agenda::{LieuResume, PlanningSalle};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;

use super::modele::{cellule, heures_grille, jours_grille};
use super::salles_formulaire::Formulaire;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::date_longue;

#[component]
pub fn GrilleSalle(
    formulaire: Formulaire,
    lieux: Vec<LieuResume>,
    salle: RwSignal<String>,
    lundi: RwSignal<Option<NaiveDate>>,
    planning: LocalResource<Result<Option<PlanningSalle>, ApiError>>,
) -> impl IntoView {
    let options: Vec<(String, String)> = lieux
        .iter()
        .map(|l| {
            let suffixe = match l.mode.as_str() {
                "jamais" => " (non réservable)",
                "sur_validation" => " (sur validation)",
                _ => "",
            };
            (l.salle_id.to_string(), format!("{}{suffixe}", l.libelle))
        })
        .collect();
    let decaler = move |jours: i64| {
        lundi.update(|l| *l = l.map(|l| l + Duration::days(jours)));
    };
    view! {
        <section class="sal-grille-section" aria-labelledby="sal-grille-titre">
            <h2 id="sal-grille-titre">"Planning de la semaine"</h2>
            <div class="sal-champs">
                <Selection id="sal-planning-salle" libelle="Salle affichée" valeur=salle options=options/>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| decaler(-7))>
                    "Semaine précédente"
                </Bouton>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| decaler(7))>
                    "Semaine suivante"
                </Bouton>
            </div>
            {move || match planning.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du planning…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| planning.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! { <p>"Aucune salle à afficher."</p> }.into_any(),
                Some(Ok(Some(p))) => tableau(formulaire, p).into_any(),
            }}
        </section>
    }
}

fn tableau(f: Formulaire, p: PlanningSalle) -> impl IntoView {
    let jours = jours_grille(&p, p.du);
    let heures = heures_grille(&p);
    let salle = p.salle_id.to_string();
    let legende = format!("{}, semaine du {}", p.salle_libelle, date_longue(p.du));
    view! {
        <div class="sal-defile">
            <table class="sal-grille">
                <caption>{legende}</caption>
                <thead>
                    <tr>
                        <th scope="col">"Heure"</th>
                        {jours.iter().map(|j| view! { <th scope="col">{date_longue(*j)}</th> }).collect_view()}
                    </tr>
                </thead>
                <tbody>
                    {heures.into_iter().map(|h| {
                        view! {
                            <tr>
                                <th scope="row">{format!("{h} h")}</th>
                                {jours.iter().map(|j| {
                                    let j = *j;
                                    let salle = salle.clone();
                                    let occupations = cellule(&p, j, h);
                                    let libre = occupations.iter().all(|o| o.genre == "libere");
                                    let nom = format!("Réserver le {} à {h} h", date_longue(j));
                                    view! {
                                        <td>
                                            {occupations.into_iter().map(|o| {
                                                let classe = match o.couleur {
                                                    Some(c) => format!("sal-bloc sal-bloc--{} sal-mat-{c}", o.genre),
                                                    None => format!("sal-bloc sal-bloc--{}", o.genre),
                                                };
                                                view! {
                                                    <div class=classe>
                                                        <strong>{o.titre}</strong>
                                                        <span>{o.detail}</span>
                                                    </div>
                                                }
                                            }).collect_view()}
                                            {libre.then(|| view! {
                                                <button
                                                    type="button"
                                                    class="sal-libre"
                                                    aria-label=nom
                                                    on:click=move |_| {
                                                        f.edition.set(None);
                                                        f.salle.set(salle.clone());
                                                        f.jour.set(j.to_string());
                                                        f.debut.set(format!("{h:02}:00"));
                                                        f.fin.set(format!("{:02}:00", h + 1));
                                                        f.montrer();
                                                    }
                                                >
                                                    "+"
                                                </button>
                                            })}
                                        </td>
                                    }
                                }).collect_view()}
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}
