//! Grille de la semaine d'une salle : cours (matière, classe, professeur selon le réglage), réservations,
//! indisponibilités et créneaux libérés. Une case libre préremplit le formulaire.

use chrono::{Datelike, Duration, NaiveDate};
use ent_types::agenda::{DemandeEchangeSalle, LieuResume, PlanningSalle};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;

use super::modele::{
    cellule, jours_grille, libelle_heure, lignes_grille, lundi_de, ANNEES_ACCEPTEES,
};
use super::salles_actions::Actions;
use super::salles_formulaire::Formulaire;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn GrilleSalle(
    formulaire: Formulaire,
    actions: Actions,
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
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                    on_click=Callback::new(move |_| lundi.set(Some(lundi_de(aujourdhui()))))>
                    "Cette semaine"
                </Bouton>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="sal-aller">"Aller à la date"</label>
                    <input
                        id="sal-aller"
                        class="ui-champ__controle"
                        type="date"
                        prop:value=move || lundi.get().map(|l| l.to_string()).unwrap_or_default()
                        on:change=move |ev| {
                            if let Ok(d) = event_target_value(&ev).parse::<NaiveDate>() {
                                if ANNEES_ACCEPTEES.contains(&d.year()) {
                                    lundi.set(Some(lundi_de(d)));
                                }
                            }
                        }
                    />
                </div>
            </div>
            {move || match planning.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du planning…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| planning.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! { <p>"Aucune salle à afficher."</p> }.into_any(),
                Some(Ok(Some(p))) => tableau(formulaire, actions, p).into_any(),
            }}
        </section>
    }
}

fn tableau(f: Formulaire, actions: Actions, p: PlanningSalle) -> impl IntoView {
    let jours = jours_grille(&p, p.du);
    let lignes = lignes_grille(&p);
    let salle = p.salle_id.to_string();
    let alternance = p
        .semaine_ab
        .as_ref()
        .map(|l| format!(" · semaine {l}"))
        .unwrap_or_default();
    let legende = format!(
        "{}, semaine du {}{alternance}",
        p.salle_libelle,
        date_longue(p.du)
    );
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
                    {lignes.into_iter().map(|l| {
                        view! {
                            <tr>
                                <th scope="row">{libelle_heure(l.debut)}</th>
                                {jours.iter().map(|j| {
                                    let j = *j;
                                    let salle = salle.clone();
                                    let occupations = cellule(&p, j, l.debut, l.jusqua);
                                    let libre = cellule(&p, j, l.debut, l.fin)
                                        .iter()
                                        .all(|o| o.genre == "libere");
                                    let nom = format!(
                                        "Réserver le {} à {}",
                                        date_longue(j),
                                        libelle_heure(l.debut)
                                    );
                                    view! {
                                        <td>
                                            {occupations.into_iter().map(|o| {
                                                let classe = match o.couleur {
                                                    Some(c) => format!("sal-bloc sal-bloc--{} sal-mat-{c}", o.genre),
                                                    None => format!("sal-bloc sal-bloc--{}", o.genre),
                                                };
                                                // La sienne, ou toutes pour le gestionnaire : le serveur le dit.
                                                let modifiable = o.reservation.and_then(|id| {
                                                    p.reservations.iter().find(|r| r.id == id && r.modifiable).cloned()
                                                });
                                                match modifiable {
                                                    Some(r) => view! {
                                                        <button
                                                            type="button"
                                                            class=format!("{classe} sal-bloc--cliquable")
                                                            aria-haspopup="dialog"
                                                            on:click=move |_| actions.ouvrir(r.clone())
                                                        >
                                                            <strong>{o.titre}</strong>
                                                            <span>{o.detail}</span>
                                                        </button>
                                                    }.into_any(),
                                                    None => {
                                                        let echange = (o.genre == "cours").then_some(DemandeEchangeSalle {
                                                            salle_id: p.salle_id,
                                                            jour: j,
                                                            heure_debut: l.debut,
                                                            heure_fin: l.fin,
                                                            motif: None,
                                                        });
                                                        view! {
                                                            <div class=classe>
                                                                <strong>{o.titre}</strong>
                                                                <span>{o.detail}</span>
                                                                {echange.map(|d| view! {
                                                                    <button type="button" class="sal-echange" on:click=move |_| actions.demander_echange(d.clone())>
                                                                        "Demander l'échange"
                                                                    </button>
                                                                })}
                                                            </div>
                                                        }.into_any()
                                                    }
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
                                                        f.debut.set(l.debut.format("%H:%M").to_string());
                                                        f.fin.set(l.fin.format("%H:%M").to_string());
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
