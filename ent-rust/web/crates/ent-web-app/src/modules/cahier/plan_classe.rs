//! Plan de classe (N5) : `/web/cahier/plan-de-classe?cours=<id>`. On touche un élève, puis la place voulue (les deux
//! élèves échangent si elle est prise). Rien n'est enregistré avant le bouton ; le serveur contrôle les droits.

use ent_web_api::plan_classe_types::{PlanClasseDto, PLAN_DIMENSION_MAX};
use ent_web_ui::{
    Alerte, Bouton, EnTetePage, EtatVide, LienBouton, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::modele_plan::Grille;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{navigation, session};

pub const ADRESSE_PLAN_CLASSE: &str = "/web/cahier/plan-de-classe";

#[component]
pub fn PagePlanClasse() -> impl IntoView {
    let query = use_query_map();
    let demande = Memo::new(move |_| {
        query
            .with(|q| q.get("cours"))
            .and_then(|c| Uuid::parse_str(c.trim()).ok())
    });
    let cours = LocalResource::new(|| async { session::client().cdt_cours().await });
    let choisi = RwSignal::new(String::new());
    view! {
        <Title text="Plan de classe"/>
        <EnTetePage
            surtitre="Cahier de textes".to_string()
            titre="Plan de classe".to_string()
            sous_titre="Touchez un élève puis la place voulue. Deux élèves échangent leurs places.".to_string()
        >
            <LienBouton href=navigation::CAHIER variante=Variante::Secondaire>"Retour au cahier de textes"</LienBouton>
        </EnTetePage>
        {move || match cours.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => match demande.get() {
                Some(id) => view! { <PlanDuCours cours=id/> }.into_any(),
                None => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cours.refetch())/> }.into_any(),
            },
            Some(Ok(c)) => {
                let options: Vec<(String, String)> = c
                    .iter()
                    .map(|c| (c.cours_id.to_string(), format!("{} ({})", c.libelle, c.cible)))
                    .collect();
                let premier = demande.get().or_else(|| c.first().map(|c| c.cours_id));
                let Some(premier) = premier else {
                    return view! {
                        <EtatVide titre="Aucun cours" message="Vous n'êtes intervenant en saisie sur aucun cours aujourd'hui."/>
                    }
                    .into_any();
                };
                if choisi.get_untracked().is_empty() {
                    choisi.set(premier.to_string());
                }
                view! {
                    {(!options.is_empty()).then(|| view! {
                        <Selection id="plan-cours" libelle="Cours" valeur=choisi options=options/>
                    })}
                    {move || Uuid::parse_str(&choisi.get()).ok().map(|id| view! { <PlanDuCours cours=id/> })}
                }
                .into_any()
            }
        }}
    }
}

#[component]
fn PlanDuCours(cours: Uuid) -> impl IntoView {
    let plan =
        LocalResource::new(move || async move { session::client().plan_classe(cours).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| plan.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match plan.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du plan…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Editeur plan=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Editeur(plan: PlanClasseDto, ecriture: Ecriture) -> impl IntoView {
    let modifiable = plan.modifiable;
    let version = plan.version;
    let cours = plan.cours_id;
    let initiale = Grille::depuis(&plan);
    let grille = RwSignal::new(initiale.clone());
    let choisi = RwSignal::new(None::<Uuid>);
    let refus = RwSignal::new(None::<String>);
    let eleves = StoredValue::new(plan.eleves.clone());
    let ordre = StoredValue::new(plan.eleves.iter().map(|e| e.id).collect::<Vec<_>>());
    let nom = move |id: Uuid| {
        eleves.with_value(|l| {
            l.iter()
                .find(|e| e.id == id)
                .map(|e| format!("{} {}", e.prenom, e.nom))
                .unwrap_or_default()
        })
    };
    let trop = move |reste: usize| {
        refus.set(
            (reste > 0).then(|| format!("{reste} élève(s) sans place : agrandissez la grille.")),
        );
    };
    let taille = move |rangees: i16, colonnes: i16| {
        grille.update(|g| g.redimensionner(rangees, colonnes));
    };
    let toucher = move |siege: (i16, i16)| {
        if !modifiable {
            return;
        }
        match choisi.get_untracked() {
            Some(eleve) => {
                grille.update(|g| g.deplacer(eleve, siege));
                choisi.set(None);
            }
            None => choisi.set(grille.with_untracked(|g| g.places.get(&siege).copied())),
        }
    };
    let enregistrer = move || {
        let corps = grille.with_untracked(|g| g.corps(version));
        ecriture.lancer(async move {
            session::client()
                .plan_classe_enregistrer(cours, &corps)
                .await
                .map(|_| "Plan de classe enregistré.".to_string())
        });
    };
    let reglage = move |libelle: &'static str,
                        valeur: fn(&Grille) -> i16,
                        appliquer: fn(&Grille, i16) -> (i16, i16)| {
        view! {
            <label class="plan-reglage">
                {libelle}
                <input
                    class="ui-champ__controle"
                    type="number"
                    min="1"
                    max=PLAN_DIMENSION_MAX.to_string()
                    prop:value=move || grille.with(valeur).to_string()
                    on:change=move |ev| {
                        if let Ok(n) = event_target_value(&ev).trim().parse::<i16>() {
                            let (r, c) = grille.with_untracked(|g| appliquer(g, n));
                            taille(r, c);
                        }
                    }
                />
            </label>
        }
    };
    view! {
        {(!modifiable).then(|| view! { <Alerte niveau=Niveau::Info titre="Lecture seule : seul le professeur du cours modifie ce plan.".to_string()/> })}
        {modifiable.then(|| view! {
            <div class="plan-barre">
                {reglage("Rangs", |g| g.rangees, |g, n| (n, g.colonnes))}
                {reglage("Places par rang", |g| g.colonnes, |g, n| (g.rangees, n))}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let reste = ordre.with_value(|o| grille.try_update(|g| g.ranger(o)).unwrap_or(0));
                    trop(reste);
                })>"Ranger par ordre alphabétique"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let reste = ordre.with_value(|o| grille.try_update(|g| g.placer_les_restants(o)).unwrap_or(0));
                    trop(reste);
                })>"Placer les élèves restants"</Bouton>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer())>"Enregistrer"</Bouton>
            </div>
        })}
        {move || refus.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
        <p class="plan-tableau">"Tableau"</p>
        <div
            // Une classe par nombre de colonnes : un attribut style est bloqué par la politique de sécurité.
            class=move || format!("plan-grille plan-grille--{}", grille.with(|g| g.colonnes))
            role="group"
            aria-label="Plan de la salle"
        >
            {move || {
                let g = grille.get();
                let initiale_de = choisi.get();
                (1..=g.rangees)
                    .flat_map(|r| (1..=g.colonnes).map(move |c| (r, c)))
                    .map(|siege| {
                        let occupant = g.places.get(&siege).copied();
                        let libelle = occupant.map(nom).unwrap_or_default();
                        let accessible = if libelle.is_empty() {
                            format!("Rang {}, place {} : libre", siege.0, siege.1)
                        } else {
                            format!("Rang {}, place {} : {libelle}", siege.0, siege.1)
                        };
                        let pris = occupant.is_some() && occupant == initiale_de;
                        view! {
                            <button
                                type="button"
                                class="plan-place"
                                class:plan-place--libre=occupant.is_none()
                                class:plan-place--choisie=pris
                                aria-label=accessible
                                aria-pressed=pris.to_string()
                                disabled=!modifiable
                                on:click=move |_| toucher(siege)
                            >
                                {libelle}
                            </button>
                        }
                    })
                    .collect_view()
            }}
        </div>
        {move || choisi.get().filter(|e| grille.with(|g| g.siege_de(*e).is_some())).map(|e| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                grille.update(|g| g.retirer(e));
                choisi.set(None);
            })>{format!("Retirer {} de sa place", nom(e))}</Bouton>
        })}
        <h2 class="plan-titre">"Élèves sans place"</h2>
        <ul class="plan-restants">
            {move || {
                let g = grille.get();
                let pris = choisi.get();
                let restants: Vec<Uuid> = ordre.with_value(|o| o.iter().copied().filter(|e| g.siege_de(*e).is_none()).collect());
                if restants.is_empty() {
                    return view! { <li>"Tout le monde a une place."</li> }.into_any();
                }
                restants
                    .into_iter()
                    .map(|id| view! {
                        <li>
                            <button
                                type="button"
                                class="plan-place"
                                class:plan-place--choisie=pris == Some(id)
                                aria-pressed=(pris == Some(id)).to_string()
                                disabled=!modifiable
                                on:click=move |_| choisi.set(Some(id))
                            >
                                {nom(id)}
                            </button>
                        </li>
                    })
                    .collect_view()
                    .into_any()
            }}
        </ul>
    }
}
