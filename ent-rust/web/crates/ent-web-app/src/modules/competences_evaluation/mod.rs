//! **Compétences d'une évaluation** (`/web/competences/evaluations/:id`, socle 22, lot C2) : on choisit les éléments que
//! porte l'évaluation puis on positionne les élèves, colonne par colonne. Le serveur décide de tout.

mod modele;

use std::collections::HashMap;

use ent_types::competences::EchelleDto;
use ent_types::competences_suivi::{ChoisirElementsDto, GrilleCompetencesDto, SaisirColonnesDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, Case, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

#[component]
pub fn PageEvaluation() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .get()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    let recharge = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let (id, _) = (id.get(), recharge.get());
        async move {
            let id = id.ok_or_else(|| ApiError::Decodage("évaluation inconnue".into()))?;
            let c = session::client();
            let grille = c.cmp_grille_evaluation(id).await?;
            let echelles = c.cmp_national().await?.echelles;
            Ok::<_, ApiError>((grille, echelles))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    view! {
        <Title text="Compétences de l'évaluation"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((g, echelles))) => view! { <Grille grille=g echelles=echelles ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Grille(
    grille: GrilleCompetencesDto,
    echelles: Vec<EchelleDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = grille.evaluation_id;
    let g = StoredValue::new(grille.clone());
    let saisi = RwSignal::new(HashMap::<(Uuid, Uuid), String>::new());
    let enregistrer = Callback::new(move |_| {
        let saisies = g.with_value(|g| modele::modifications(g, &saisi.get_untracked()));
        if saisies.is_empty() {
            ecriture
                .manque("Aucune évaluation à enregistrer : saisissez au moins un positionnement.");
            return;
        }
        ecriture.lancer(async move {
            let n = saisies.len();
            session::client()
                .cmp_grille_saisir(id, &SaisirColonnesDto { saisies })
                .await?;
            Ok(format!("{n} case(s) enregistrée(s)."))
        });
    });
    let en_attente =
        Memo::new(move |_| saisi.with(|s| g.with_value(|g| modele::modifications(g, s).len())));
    let entetes = grille.elements.clone();
    view! {
        <EnTetePage
            surtitre="Compétences de l'évaluation".to_string()
            titre=grille.titre.clone()
            sous_titre=date_complete(grille.date)
        />
        {grille.peut_saisir.then(|| view! { <ChoixElements grille=grille.clone() ecriture=ecriture en_attente=en_attente/> })}
        {if grille.elements.is_empty() {
            view! { <EtatVide titre="Aucune compétence" message="Cette évaluation ne porte encore aucun élément du référentiel."/> }.into_any()
        } else {
            view! {
                <div class="ui-tableau-defile">
                    <table class="ui-tableau">
                        <caption class="ui-sr">"Positionnement de chaque élève sur chaque compétence"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Élève"</th>
                                {entetes.iter().map(|e| view! { <th scope="col" title=e.libelle.clone()>{format!("{} — {}", e.code, e.libelle)}</th> }).collect_view()}
                            </tr>
                        </thead>
                        <tbody>
                            {grille.eleves.iter().map(|l| {
                                let nom = format!("{} {}", l.nom, l.prenom);
                                let empeche = l.empeche.clone();
                                let cases = l.cases.iter().map(|c| {
                                    if let Some(m) = &empeche {
                                        return view! { <td>{modele::libelle_empeche(m)}</td> }.into_any();
                                    }
                                    let cle = (l.eleve_id, c.element_id);
                                    let initiale = modele::valeur(c);
                                    let echelle = echelles.iter().find(|e| e.code == c.echelle_code);
                                    let options = modele::options_case(echelle, &initiale);
                                    let libelle = entetes.iter().find(|e| e.id == c.element_id).map(|e| e.code.clone()).unwrap_or_default();
                                    let desactive = !grille.peut_saisir || !l.saisie_ouverte;
                                    view! {
                                        <td>
                                            <select
                                                class="ui-champ__controle"
                                                aria-label=format!("{nom}, {libelle}")
                                                disabled=desactive
                                                on:change=move |ev| {
                                                    let v = event_target_value(&ev);
                                                    saisi.update(|s| { s.insert(cle, v); });
                                                }
                                            >
                                                {options.into_iter().map(|(v, t)| {
                                                    let choisi = v == initiale;
                                                    view! { <option value=v selected=choisi>{t}</option> }
                                                }).collect_view()}
                                            </select>
                                        </td>
                                    }.into_any()
                                }).collect_view();
                                view! { <tr><th scope="row">{nom.clone()}</th>{cases}</tr> }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
                {grille.peut_saisir.then(|| view! {
                    <p role="status">{move || match en_attente.get() {
                        0 => "Aucune modification à enregistrer.".to_string(),
                        1 => "1 case modifiée, pas encore enregistrée.".to_string(),
                        n => format!("{n} cases modifiées, pas encore enregistrées."),
                    }}</p>
                    <Bouton variante=Variante::Primaire
                        desactive=Signal::derive(move || ecriture.en_cours.get() || en_attente.get() == 0)
                        on_click=enregistrer>"Enregistrer les compétences"</Bouton>
                })}
            }.into_any()
        }}
    }
}

/// Choix des éléments que porte l'évaluation (CMP-120).
#[component]
fn ChoixElements(
    grille: GrilleCompetencesDto,
    ecriture: Ecriture,
    en_attente: Memo<usize>,
) -> impl IntoView {
    let id = grille.evaluation_id;
    let mut tous = grille.elements.clone();
    for e in &grille.disponibles {
        if !tous.iter().any(|x| x.id == e.id) {
            tous.push(e.clone());
        }
    }
    let coches: Vec<(Uuid, String, RwSignal<bool>)> = tous
        .into_iter()
        .map(|e| {
            let coche = grille.elements.iter().any(|x| x.id == e.id);
            (
                e.id,
                format!("{} — {}", e.code, e.libelle),
                RwSignal::new(coche),
            )
        })
        .collect();
    let nombre = {
        let coches = coches.clone();
        Signal::derive(move || coches.iter().filter(|c| c.2.get()).count())
    };
    let choix = StoredValue::new(coches.clone());
    let valider = Callback::new(move |_| {
        // L'ordre des colonnes est celui de la liste : éléments déjà choisis puis nouveaux.
        let element_ids = choix.with_value(|c| {
            c.iter()
                .filter(|x| x.2.get_untracked())
                .map(|x| x.0)
                .collect()
        });
        ecriture.lancer(async move {
            session::client()
                .cmp_grille_elements(id, &ChoisirElementsDto { element_ids })
                .await?;
            Ok("Compétences de l'évaluation enregistrées.".to_string())
        });
    });
    view! {
        <details open=grille.elements.is_empty()>
            <summary>"Choisir les compétences évaluées"</summary>
            {if coches.is_empty() {
                view! { <p>"Aucun référentiel publié pour cette matière."</p> }.into_any()
            } else {
                coches.into_iter().map(|(id, libelle, coche)| view! {
                    <Case id=format!("cmp-ev-{id}") libelle=libelle coche=coche/>
                }).collect_view().into_any()
            }}
            {move || (nombre.get() > modele::ELEMENTS_CONSEILLES).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Au-delà de 8 compétences, la saisie devient lourde et le bilan illisible."/>
            })}
            {move || (en_attente.get() > 0).then(|| view! {
                <p>"Enregistrez d'abord les compétences saisies : changer le choix recharge la grille."</p>
            })}
            <Bouton variante=Variante::Secondaire
                desactive=Signal::derive(move || ecriture.en_cours.get() || en_attente.get() != 0)
                on_click=valider>"Enregistrer le choix"</Bouton>
        </details>
    }
}
