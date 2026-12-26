//! `/web/rh/rapports` (RH9, et effectifs par régime RH23) : agrégats sous secret statistique, avec exports CSV.

use chrono::{Datelike, NaiveDate};
use ent_types::paie_rh::*;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Squelette, Variante};
use leptos::prelude::*;

use super::modele::*;
use super::{a_l_un, exporter, Page};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

const ACTIONS: &[&str] = &[
    "rh.rapports",
    "paie.lire_agrege",
    "paie.lire_remunerations",
    "paie.remunerations.gerer",
    "rh.regime.lire",
    "rh.regime.confirmer",
];

#[component]
pub fn PageRapportsRh() -> impl IntoView {
    view! {
        <Page titre="Rapports RH" sous_titre="Effectifs, masse salariale et rémunérations agrégés. Les petits effectifs sont masqués." actions={ACTIONS}>
            <Contenu/>
        </Page>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || {
            let m = moteur.get();
            view! {
                {m.a("rh.rapports").then(|| view! { <Effectifs ecriture=ecriture/> })}
                {m.a("paie.lire_agrege").then(|| view! { <Masse ecriture=ecriture/> })}
                {a_l_un(&m, &["paie.lire_remunerations", "paie.remunerations.gerer"]).then(|| view! { <Comparaison ecriture=ecriture/> })}
                {a_l_un(&m, &["rh.rapports", "rh.regime.lire", "rh.regime.confirmer"]).then(|| view! { <ParRegime ecriture=ecriture/> })}
            }
        }}
    }
}

#[component]
fn Effectifs(ecriture: Ecriture) -> impl IntoView {
    let jour = aujourdhui();
    let debut = NaiveDate::from_ymd_opt(jour.year(), 1, 1).unwrap_or(jour);
    let au = RwSignal::new(jour.to_string());
    let depuis = RwSignal::new(debut.to_string());
    let donnees = LocalResource::new(move || {
        let (a, d) = (au.get(), depuis.get());
        async move {
            match (lire_date(&a), lire_date(&d)) {
                (Some(a), Some(d)) => Some(session::client().rhs_effectifs(a, d).await),
                _ => None,
            }
        }
    });
    view! {
        <section class="rhe-section" aria-labelledby="rap-effectifs">
            <h2 id="rap-effectifs" class="vs-section-titre">"Effectifs et seuils"</h2>
            <div class="rhe-grille">
                <ChampTexte id="rap-au" libelle="À la date du" genre="date" valeur=au/>
                <ChampTexte id="rap-depuis" libelle="Entrées et sorties depuis le" genre="date" valeur=depuis/>
            </div>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des effectifs…"/> }.into_any(),
                Some(None) => view! { <p class="texte-attenue">"Indiquez les deux dates."</p> }.into_any(),
                Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Some(Ok(r))) => vue_effectifs(r, ecriture).into_any(),
            }}
        </section>
    }
}

fn vue_effectifs(r: RapportEffectifsDto, ecriture: Ecriture) -> impl IntoView {
    let lignes: Vec<Vec<String>> = r
        .par_type_contrat
        .iter()
        .map(|c| {
            vec![
                libelle(&CATEGORIES_CONTRAT, &c.categorie),
                ou_masque(c.effectif, |n| n.to_string()),
            ]
        })
        .collect();
    let contenu = csv(&["Type de contrat", "Effectif"], &lignes);
    let total = ou_masque(r.total, |n| n.to_string());
    let entrees = ou_masque(r.entrees, |n| n.to_string());
    let sorties = ou_masque(r.sorties, |n| n.to_string());
    view! {
        <table class="rhe-tableau">
            <caption>"Effectifs par type de contrat"</caption>
            <thead><tr><th scope="col">"Type de contrat"</th><th scope="col">"Effectif"</th></tr></thead>
            <tbody>
                {lignes.into_iter().map(|l| view! { <tr><th scope="row">{l[0].clone()}</th><td>{l[1].clone()}</td></tr> }).collect_view()}
            </tbody>
        </table>
        <p>{format!("Total : {total} · Entrées : {entrees} · Sorties : {sorties}")}</p>
        <ul class="rhe-liste">
            {r.seuils.into_iter().map(|s| {
                let etat = if s.atteint { "atteint" } else { "non atteint" };
                view! { <li class="rhe-ligne"><strong>{s.libelle}</strong><span>{format!("Seuil de {} : {etat}", s.seuil)}</span></li> }
            }).collect_view()}
        </ul>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, "rh-effectifs.csv", &contenu))>
            "Exporter les effectifs (CSV)"
        </Bouton>
    }
}

#[component]
fn Masse(ecriture: Ecriture) -> impl IntoView {
    let mois = RwSignal::new(aujourdhui().format("%Y-%m").to_string());
    let donnees = LocalResource::new(move || {
        let m = mois.get();
        async move {
            match lire_mois(&m) {
                Some(m) => Some(session::client().rhs_masse_salariale(m).await),
                None => None,
            }
        }
    });
    view! {
        <section class="rhe-section" aria-labelledby="rap-masse">
            <h2 id="rap-masse" class="vs-section-titre">"Masse salariale"</h2>
            <ChampTexte id="rap-mois" libelle="Mois" genre="month" valeur=mois/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la masse salariale…"/> }.into_any(),
                Some(None) => view! { <p class="texte-attenue">"Indiquez un mois."</p> }.into_any(),
                Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Some(Ok(r))) => {
                    let lignes: Vec<Vec<String>> = r.categories.iter().map(|c| vec![
                        libelle(&CATEGORIES_CONTRAT, &c.categorie),
                        ou_masque(c.effectif, |n| n.to_string()),
                        ou_masque(c.masse_base_centimes, euros),
                    ]).collect();
                    let contenu = csv(&["Catégorie", "Effectif", "Masse de base"], &lignes);
                    let total = ou_masque(r.total_base_centimes, euros);
                    view! {
                        <table class="rhe-tableau">
                            <caption>"Masse salariale de base par catégorie"</caption>
                            <thead><tr><th scope="col">"Catégorie"</th><th scope="col">"Effectif"</th><th scope="col">"Masse de base"</th></tr></thead>
                            <tbody>
                                {lignes.into_iter().map(|l| view! { <tr><th scope="row">{l[0].clone()}</th><td>{l[1].clone()}</td><td>{l[2].clone()}</td></tr> }).collect_view()}
                            </tbody>
                        </table>
                        <p>{format!("Total : {total}")}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, "rh-masse-salariale.csv", &contenu))>
                            "Exporter la masse salariale (CSV)"
                        </Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// La lecture est journalisée par le serveur : elle n'a lieu qu'à la demande.
#[component]
fn Comparaison(ecriture: Ecriture) -> impl IntoView {
    let au = RwSignal::new(aujourdhui().to_string());
    let demande = RwSignal::new(None::<NaiveDate>);
    let donnees = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                Some(d) => Some(session::client().rhs_comparaison(d).await),
                None => None,
            }
        }
    });
    view! {
        <section class="rhe-section" aria-labelledby="rap-comp">
            <h2 id="rap-comp" class="vs-section-titre">"Comparaison des rémunérations de référence"</h2>
            <p class="texte-attenue">"Cette consultation est enregistrée."</p>
            <div class="rhe-actions">
                <ChampTexte id="rap-comp-au" libelle="À la date du" genre="date" valeur=au/>
                <Bouton on_click=Callback::new(move |_| demande.set(lire_date(&au.get_untracked())))>"Afficher"</Bouton>
            </div>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la comparaison…"/> }.into_any(),
                Some(None) => ().into_any(),
                Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Some(Ok(l))) if l.is_empty() => view! { <EtatVide titre="Aucune donnée"/> }.into_any(),
                Some(Some(Ok(l))) => {
                    let lignes: Vec<Vec<String>> = l.iter().map(|c| vec![
                        libelle(&CATEGORIES_CONTRAT, &c.categorie),
                        ou_masque(c.effectif, |n| n.to_string()),
                        ou_masque(c.minimum_centimes, euros),
                        ou_masque(c.mediane_centimes, euros),
                        ou_masque(c.maximum_centimes, euros),
                    ]).collect();
                    let contenu = csv(&["Catégorie", "Effectif", "Minimum", "Médiane", "Maximum"], &lignes);
                    view! {
                        <table class="rhe-tableau">
                            <caption>"Comparaison des salaires par catégorie"</caption>
                            <thead><tr><th scope="col">"Catégorie"</th><th scope="col">"Effectif"</th><th scope="col">"Minimum"</th><th scope="col">"Médiane"</th><th scope="col">"Maximum"</th></tr></thead>
                            <tbody>
                                {lignes.into_iter().map(|l| view! { <tr><th scope="row">{l[0].clone()}</th><td>{l[1].clone()}</td><td>{l[2].clone()}</td><td>{l[3].clone()}</td><td>{l[4].clone()}</td></tr> }).collect_view()}
                            </tbody>
                        </table>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, "rh-remunerations.csv", &contenu))>
                            "Exporter la comparaison (CSV)"
                        </Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn ParRegime(ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().rhs_effectifs_regimes().await });
    view! {
        <section class="rhe-section" aria-labelledby="rap-regime">
            <h2 id="rap-regime" class="vs-section-titre">"Effectifs par régime confirmé"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des effectifs par régime…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun régime confirmé"/> }.into_any(),
                Some(Ok(l)) => {
                    let lignes: Vec<Vec<String>> = l.iter().map(|c| vec![
                        libelle(&REGIMES, &c.regime_juridique),
                        libelle(&TRAITEMENTS, &c.traitement),
                        ou_masque(c.effectif, |n| n.to_string()),
                    ]).collect();
                    let contenu = csv(&["Régime", "Traitement", "Effectif"], &lignes);
                    view! {
                        <table class="rhe-tableau">
                            <caption>"Effectifs par régime"</caption>
                            <thead><tr><th scope="col">"Régime"</th><th scope="col">"Traitement"</th><th scope="col">"Effectif"</th></tr></thead>
                            <tbody>
                                {lignes.into_iter().map(|l| view! { <tr><th scope="row">{l[0].clone()}</th><td>{l[1].clone()}</td><td>{l[2].clone()}</td></tr> }).collect_view()}
                            </tbody>
                        </table>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(ecriture, "rh-effectifs-par-regime.csv", &contenu))>
                            "Exporter par régime (CSV)"
                        </Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}
