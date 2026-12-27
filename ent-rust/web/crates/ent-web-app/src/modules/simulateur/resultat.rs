//! Un scénario : départ et hypothèses, puis résultat, matières et actions.

use ent_types::simulateur::SimScenarioDto;
use ent_web_ui::{Alerte, Bouton, Niveau, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::hypotheses::Hypotheses;
use super::modele::{centiemes, libelle_origine, libelle_rang, phrase_ecart, points_courbe};
use crate::modules::recouvrement::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn Scenario(id: Uuid, changer: Callback<Option<Uuid>>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let scenario = LocalResource::new(move || {
        version.get();
        async move { session::client().simulateur_scenario(id).await }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    view! {
        {move || match scenario.get() {
            None => view! { <Squelette lignes=8 libelle="Calcul…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(s)) => view! { <Contenu s=s recharger=recharger changer=changer/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(
    s: SimScenarioDto,
    recharger: Callback<()>,
    changer: Callback<Option<Uuid>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.resume.id;
    let archive = s.resume.archive;
    let donnees = StoredValue::new(s.clone());
    view! {
        <Actions id=id archive=archive changer=changer/>
        {(s.services_sans_heures > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("{} service(s) sans heures : total sous-évalué", s.services_sans_heures)/>
        })}
        {(s.classes_sans_niveau > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("{} classe(s) sans niveau : non comptées", s.classes_sans_niveau)/>
        })}
        <Depart s=s.clone()/>
        {move || (!archive && moteur.get().a_etablissement("pilotage.parametrer"))
            .then(|| view! { <Hypotheses s=donnees.get_value() recharger=recharger/> })}
        <Resultat s=s/>
    }
}

#[component]
fn Actions(id: Uuid, archive: bool, changer: Callback<Option<Uuid>>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let a_archiver = RwSignal::new(false);
    let csv = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().simulateur_csv(id).await?;
            enregistrer_telechargement("simulation.csv", "text/csv;charset=utf-8", &octets)
                .map_err(ent_web_api::ApiError::Decodage)?;
            Ok("Fichier CSV enregistré.".to_string())
        });
    };
    let dupliquer = move |_| {
        ecriture.lancer(async move {
            let s = session::client().simulateur_dupliquer(id).await?;
            changer.run(Some(s.resume.id));
            Ok("Scénario dupliqué.".to_string())
        });
    };
    let archiver = move |_| {
        ecriture.lancer(async move {
            session::client().simulateur_archiver(id).await?;
            changer.run(None);
            Ok("Scénario archivé.".to_string())
        });
    };
    let imprimer = move |_| {
        if let Some(w) = web_sys::window() {
            let _ = w.print();
        }
    };
    view! {
        <div class="ui-barre-action">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(csv)>"Exporter (CSV)"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(imprimer)>"Imprimer"</Bouton>
            {move || moteur.get().a_etablissement("pilotage.parametrer").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(dupliquer)>"Dupliquer"</Bouton>
                {(!archive).then(|| view! {
                    {move || if a_archiver.get() {
                        view! { <Bouton en_cours=ecriture.en_cours on_click=Callback::new(archiver)>"Confirmer l'archivage"</Bouton> }.into_any()
                    } else {
                        view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_archiver.set(true))>"Archiver"</Bouton> }.into_any()
                    }}
                })}
            })}
        </div>
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn Depart(s: SimScenarioDto) -> impl IntoView {
    let noms: Vec<(Uuid, String)> = s
        .niveaux
        .iter()
        .map(|n| (n.niveau_id, n.libelle.clone()))
        .collect();
    view! {
        <section class="classe-section" aria-labelledby="sim-depart">
            <h2 id="sim-depart">{format!("Départ : {}", s.resume.annee_libelle)}</h2>
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption>"Point de départ et hypothèses par niveau"</caption>
                    <thead><tr>
                        <th scope="col">"Niveau"</th><th scope="col">"Élèves"</th><th scope="col">"Divisions"</th><th scope="col">"Heures"</th>
                        <th scope="col">"Ensuite"</th><th scope="col">"Montée"</th><th scope="col">"Redoublement"</th><th scope="col">"Entrants"</th><th scope="col">"Hypothèse"</th>
                    </tr></thead>
                    <tbody>
                        {s.niveaux.into_iter().map(|n| {
                            let suivant = n.niveau_suivant_id
                                .and_then(|x| noms.iter().find(|(i, _)| *i == x).map(|(_, l)| l.clone()))
                                .unwrap_or_else(|| "Sortie".to_string());
                            view! {
                                <tr>
                                    <th scope="row">{n.libelle}</th>
                                    <td>{n.effectif_base}</td>
                                    <td>{n.divisions_base}</td>
                                    <td>{centiemes(n.heures_base_centiemes)}</td>
                                    <td>{suivant}</td>
                                    <td>{format!("{} %", centiemes(n.taux_montee_bp))}</td>
                                    <td>{format!("{} %", centiemes(n.taux_redoublement_bp))}</td>
                                    <td>{n.entrants_annuels}</td>
                                    <td>{libelle_origine(&n.origine)}</td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </section>
    }
}

#[component]
fn Resultat(s: SimScenarioDto) -> impl IntoView {
    let totaux: Vec<i64> = s.annees.iter().map(|a| a.total.effectif).collect();
    let points = points_courbe(&totaux, 300.0, 100.0);
    let dernier = s.annees.last().map(phrase_ecart).unwrap_or_default();
    let annees = StoredValue::new(s.annees);
    let entetes = move || {
        annees.with_value(|a| {
            a.iter()
                .map(|x| view! { <th scope="col">{libelle_rang(x.rang)}</th> })
                .collect_view()
        })
    };
    let argent = annees.with_value(|a| a.iter().any(|x| x.estimation_centimes.is_some()));
    view! {
        <section class="classe-section" aria-labelledby="sim-resultat">
            <h2 id="sim-resultat">"Résultat"</h2>
            <p><strong>{format!("Au terme : {dernier}.")}</strong></p>
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption>"Élèves (divisions) par niveau"</caption>
                    <thead><tr><th scope="col">"Niveau"</th>{entetes()}</tr></thead>
                    <tbody>
                        {s.niveaux.iter().enumerate().map(|(i, n)| view! {
                            <tr>
                                <th scope="row">{n.libelle.clone()}</th>
                                {annees.with_value(|a| a.iter().map(|x| {
                                    let c = x.niveaux.get(i).map(|c| format!("{} ({})", c.effectif, c.divisions)).unwrap_or_default();
                                    view! { <td>{c}</td> }
                                }).collect_view())}
                            </tr>
                        }).collect_view()}
                        <tr>
                            <th scope="row">"Total"</th>
                            {annees.with_value(|a| a.iter().map(|x| view! { <td>{format!("{} ({})", x.total.effectif, x.total.divisions)}</td> }).collect_view())}
                        </tr>
                        <tr>
                            <th scope="row">"Heures par semaine"</th>
                            {annees.with_value(|a| a.iter().map(|x| view! { <td>{centiemes(x.total.heures_centiemes)}</td> }).collect_view())}
                        </tr>
                        <tr>
                            <th scope="row">"Écart"</th>
                            {annees.with_value(|a| a.iter().map(|x| view! { <td>{(x.rang > 0).then(|| phrase_ecart(x))}</td> }).collect_view())}
                        </tr>
                        {argent.then(|| view! {
                            <tr>
                                <th scope="row">"Estimation (recettes moins coûts)"</th>
                                {annees.with_value(|a| a.iter().map(|x| view! { <td>{x.estimation_centimes.map(euros)}</td> }).collect_view())}
                            </tr>
                        })}
                    </tbody>
                </table>
            </div>
            <svg viewBox="-4 -4 308 108" width="100%" height="140" preserveAspectRatio="none" role="img" aria-label="Courbe de l'effectif total ; les valeurs sont dans le tableau ci-dessus">
                <polyline points=points fill="none" stroke="currentColor" stroke-width="2"></polyline>
            </svg>
            {(!s.matieres.is_empty()).then(|| view! {
                <div class="ui-tableau-defile">
                    <table class="ui-tableau">
                        <caption>"Heures par matière, à la dernière année"</caption>
                        <thead><tr><th scope="col">"Matière"</th><th scope="col">"Aujourd'hui"</th><th scope="col">"Projeté"</th><th scope="col">"Écart en postes"</th></tr></thead>
                        <tbody>
                            {s.matieres.into_iter().map(|m| view! {
                                <tr>
                                    <th scope="row">{m.matiere}</th>
                                    <td>{centiemes(m.heures_actuelles_centiemes)}</td>
                                    <td>{centiemes(m.heures_projetees_centiemes)}</td>
                                    <td>{centiemes(m.ecart_postes_centiemes)}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            })}
        </section>
    }
}
