//! Élèves sans solution (Affelnet, Parcoursup) et demandes de réorientation : suivi, actions, clôture motivée, instruction, décision.

use chrono::NaiveDate;
use ent_web_api::{ReorientationOri, SuiviOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixPersonnel;
use super::modele::{date_fr, utc_vers_paris};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const NATURES_ACTION: [(&str, &str); 5] = [
    ("appel", "Appel"),
    ("rendez_vous", "Rendez-vous"),
    ("commission", "Commission"),
    ("cio", "CIO"),
    ("autre", "Autre"),
];

const MOTIFS_CLOTURE: [(&str, &str); 6] = [
    ("inscrit_lycee", "Inscrit en lycée"),
    ("apprentissage", "Apprentissage"),
    ("emploi", "Emploi"),
    ("depart_hors_academie", "Départ hors académie"),
    ("injoignable_signale", "Injoignable, signalé"),
    ("autre_solution", "Autre solution"),
];

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

fn opt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

fn libelle_origine(o: &str) -> &'static str {
    if o == "parcoursup" {
        "Parcoursup"
    } else {
        "Affelnet"
    }
}

fn libelle_reorientation(e: &str) -> &'static str {
    match e {
        "demandee" => "Demandée",
        "instruite" => "Instruite",
        "procedure_ouverte" => "Procédure ouverte",
        "refusee" => "Refusée",
        "abandonnee" => "Abandonnée",
        _ => "Inconnue",
    }
}

#[component]
pub fn SansSolution() -> impl IntoView {
    let etat = RwSignal::new("ouvert".to_string());
    let liste = LocalResource::new(move || {
        let e = etat.get();
        async move { session::client().ori_suivis(Some(e.as_str())).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-ss">
            <h2 id="ori-ss" class="vs-section-titre">"Élèves sans solution"</h2>
            <Alerte niveau=Niveau::Info titre="Le calcul ouvre un suivi pour chaque élève sans résultat ou sans admission à la date de contrôle. Seule une personne clôture un suivi, avec un motif."/>
            <Selection id="ori-ss-etat" libelle="Suivis" valeur=etat options=vec![
                ("ouvert".to_string(), "Ouverts".to_string()),
                ("clos".to_string(), "Clos".to_string()),
            ]/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let (a, p) = session::client().ori_sans_solution_calculer().await?;
                        Ok(format!("Suivis ouverts : {a} Affelnet, {p} Parcoursup."))
                    });
                })>"Recalculer les élèves sans solution"</Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun suivi" message="Aucun suivi dans votre périmètre."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|s| view! { <Suivi s=s ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
        <Reorientations/>
    }
}

#[component]
fn Suivi(s: SuiviOri, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let ouvert = s.etat == "ouvert";
    let actions =
        LocalResource::new(move || async move { session::client().ori_suivi_actions(id).await });
    let nature = RwSignal::new("appel".to_string());
    let jour = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let motif = RwSignal::new("inscrit_lycee".to_string());
    let precision = RwSignal::new(String::new());
    let resp = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <details>
            <summary>
                <strong>{s.nom.clone()} " " {s.prenom.clone()}</strong> " "
                <Badge libelle=libelle_origine(&s.origine) ton=TonEtat::Neutre/> " "
                <Badge libelle=if ouvert { "Ouvert" } else { "Clos" } ton=if ouvert { TonEtat::Avertissement } else { TonEtat::Ok }/>
                " depuis le " {date_fr(utc_vers_paris(s.ouvert_le).0)}
            </summary>
            {s.clos_motif.clone().map(|m| view! { <p>"Clos : " {m} {s.clos_precision.clone().map(|p| format!(" ({p})"))}</p> })}
            {move || match actions.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>{l.into_iter().map(|a| view! {
                        <li>{date_fr(a.le)} " — " {a.nature} {a.note.map(|n| format!(" : {n}"))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            {ouvert.then(|| view! {
                <h4 class="vs-sous-titre">"Responsable du suivi"</h4>
                <ChoixPersonnel id=format!("ori-ss-{id}-resp") choisi=resp/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some((u, _)) = resp.get_untracked() else { return };
                        ecriture.lancer(async move {
                            session::client().ori_suivi_responsable(id, u).await?;
                            Ok("Responsable désigné.".to_string())
                        });
                    })>"Désigner"</Bouton>
                </div>
                <h4 class="vs-sous-titre">"Ajouter une action"</h4>
                <Selection id=format!("ori-ss-{id}-nat") libelle="Nature" valeur=nature options=options(&NATURES_ACTION)/>
                <ChampTexte id=format!("ori-ss-{id}-jour") libelle="Jour" valeur=jour genre="date"/>
                <ChampTexte id=format!("ori-ss-{id}-note") libelle="Note" valeur=note/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(j) = NaiveDate::parse_from_str(jour.get_untracked().trim(), "%Y-%m-%d") else { return };
                        let (n, t) = (nature.get_untracked(), opt(&note.get_untracked()));
                        ecriture.lancer(async move {
                            session::client().ori_suivi_action(id, &n, j, t.as_deref()).await?;
                            Ok("Action enregistrée.".to_string())
                        });
                    })>"Enregistrer l'action"</Bouton>
                </div>
                <h4 class="vs-sous-titre">"Clôturer le suivi"</h4>
                <Selection id=format!("ori-ss-{id}-motif") libelle="Motif de clôture" valeur=motif options=options(&MOTIFS_CLOTURE)/>
                <ChampTexte id=format!("ori-ss-{id}-prec") libelle="Précision" valeur=precision/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (m, p) = (motif.get_untracked(), opt(&precision.get_untracked()));
                        ecriture.lancer(async move {
                            session::client().ori_suivi_clore(id, &m, p.as_deref()).await?;
                            Ok("Suivi clos.".to_string())
                        });
                    })>"Clôturer"</Bouton>
                </div>
            })}
        </details>
    }
}

#[component]
fn Reorientations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_reorientations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-reo">
            <h2 id="ori-reo" class="vs-section-titre">"Demandes de réorientation"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande de réorientation dans votre périmètre."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| view! { <Reorientation r=r ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Reorientation(r: ReorientationOri, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let avis = RwSignal::new(String::new());
    let issue = RwSignal::new("procedure_ouverte".to_string());
    let motif = RwSignal::new(String::new());
    let instruire = r.etat == "demandee";
    let decider = matches!(r.etat.as_str(), "demandee" | "instruite");
    view! {
        <details>
            <summary>
                <strong>{r.motif.clone()}</strong> " "
                <Badge libelle=libelle_reorientation(&r.etat) ton=TonEtat::Neutre/>
            </summary>
            {r.avis_equipe.clone().map(|a| view! { <p>"Avis de l'équipe : " {a}</p> })}
            {r.decision_motif.clone().map(|m| view! { <p>"Motif de la décision : " {m}</p> })}
            {instruire.then(|| view! {
                <ZoneTexte id=format!("ori-reo-{id}-avis") libelle="Avis de l'équipe" valeur=avis/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let a = avis.get_untracked().trim().to_string();
                        if a.is_empty() { return }
                        ecriture.lancer(async move {
                            session::client().ori_reorientation_instruire(id, &a).await?;
                            Ok("Avis enregistré.".to_string())
                        });
                    })>"Enregistrer l'avis"</Bouton>
                </div>
            })}
            {decider.then(|| view! {
                <Selection id=format!("ori-reo-{id}-issue") libelle="Décision" valeur=issue options=vec![
                    ("procedure_ouverte".to_string(), "Ouvrir la procédure".to_string()),
                    ("refusee".to_string(), "Refuser (motif obligatoire)".to_string()),
                ]/>
                <ChampTexte id=format!("ori-reo-{id}-motif") libelle="Motif" valeur=motif/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (i, m) = (issue.get_untracked(), opt(&motif.get_untracked()));
                        ecriture.lancer(async move {
                            session::client().ori_reorientation_decider(id, &i, m.as_deref()).await?;
                            Ok("Décision enregistrée.".to_string())
                        });
                    })>"Décider"</Bouton>
                </div>
            })}
        </details>
    }
}
