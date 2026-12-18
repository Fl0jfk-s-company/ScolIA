//! Rencontres obligatoires (3e, 2de) : campagne par niveau, tableau de suivi, proposition d'un rendez-vous, clôture.
//! Le serveur juge la portée de chaque élève ; la famille confirme ou décline depuis son espace.

use chrono::NaiveDate;
use ent_web_api::{CampagneOri, RencontreOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date_fr, instant_depuis_saisie, libelle_etat_rencontre, plage_fr};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn ton(etat: &str) -> TonEtat {
    match etat {
        "faite" => TonEtat::Ok,
        "refusee" | "impossible" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn Rencontres() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_campagnes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-renc">
            <h2 id="ori-renc" class="vs-section-titre">"Rencontres obligatoires"</h2>
            <Alerte niveau=Niveau::Info titre="Chaque élève de 3e et de 2de doit se voir proposer une rencontre. Une campagne ouvre une rencontre attendue par élève du niveau ; refus ou impossibilité se motivent."/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Ouvrez une campagne pour un niveau."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <Campagne c=c/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Ouvrir une campagne"</summary>
                <Ouverture ecriture=ecriture/>
            </details>
        </section>
    }
}

#[component]
fn Ouverture(ecriture: Ecriture) -> impl IntoView {
    let plan = LocalResource::new(|| async { session::client().ori_plan().await });
    let niveau = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    view! {
        {move || match plan.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(_)) => view! { <p>"Vous n'avez pas le droit d'ouvrir une campagne."</p> }.into_any(),
            Some(Ok(p)) => {
                let options: Vec<(String, String)> = p.iter().map(|n| (n.niveau_id.to_string(), n.niveau.clone())).collect();
                view! {
                    <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        let Ok(n) = niveau.get_untracked().parse::<Uuid>() else { return };
                        let (Ok(d), Ok(f)) = (
                            NaiveDate::parse_from_str(debut.get_untracked().trim(), "%Y-%m-%d"),
                            NaiveDate::parse_from_str(fin.get_untracked().trim(), "%Y-%m-%d"),
                        ) else { return };
                        ecriture.lancer(async move {
                            session::client().ori_campagne_ouvrir(n, d, f).await?;
                            Ok("Campagne ouverte.".to_string())
                        });
                    }>
                        <Selection id="ori-camp-niveau" libelle="Niveau" valeur=niveau options=options/>
                        <ChampTexte id="ori-camp-debut" libelle="Début de la période" valeur=debut genre="date" requis=true/>
                        <ChampTexte id="ori-camp-fin" libelle="Fin de la période" valeur=fin genre="date" requis=true/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ouvrir"</Bouton>
                        </div>
                    </form>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Campagne(c: CampagneOri) -> impl IntoView {
    let id = c.id;
    let tableau =
        LocalResource::new(move || async move { session::client().ori_tableau(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <details>
            <summary>
                <strong>{c.niveau.clone()}</strong> " : du " {date_fr(c.periode_debut)} " au " {date_fr(c.periode_fin)} " "
                <Badge libelle=format!("{} à proposer", c.attendues) ton=TonEtat::Neutre/> " "
                <Badge libelle=format!("{} proposée(s)", c.proposees) ton=TonEtat::Neutre/> " "
                <Badge libelle=format!("{} confirmée(s)", c.confirmees) ton=TonEtat::Neutre/> " "
                <Badge libelle=format!("{} faite(s)", c.faites) ton=TonEtat::Ok/> " "
                <Badge libelle=format!("{} refusée(s)", c.refusees + c.impossibles) ton=TonEtat::Avertissement/>
            </summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun élève dans votre périmètre."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| view! { <Ligne r=r ecriture=ecriture/> }).collect_view().into_any(),
            }}
        </details>
    }
}

#[component]
fn Ligne(r: RencontreOri, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let issue = RwSignal::new("faite".to_string());
    let faite = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ouverte = !matches!(r.etat.as_str(), "faite" | "refusee" | "impossible");
    view! {
        <details>
            <summary>
                <strong>{r.nom.clone()} " " {r.prenom.clone()}</strong>
                {r.classe.clone().map(|c| view! { " (" {c} ")" })}
                " " <Badge libelle=libelle_etat_rencontre(&r.etat) ton=ton(&r.etat)/>
                {r.prevue_le.map(|d| view! { " " {plage_fr(d, d)} })}
            </summary>
            {r.motif.clone().map(|m| view! { <p>"Motif : " {m}</p> })}
            {ouverte.then(|| view! {
                <ChampTexte id=format!("ori-renc-{id}-jour") libelle="Jour proposé" valeur=jour genre="date"/>
                <ChampTexte id=format!("ori-renc-{id}-heure") libelle="Heure (heure de Paris)" valeur=heure genre="time"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(i) = instant_depuis_saisie(&jour.get_untracked(), &heure.get_untracked()) else { return };
                        ecriture.lancer(async move {
                            session::client().ori_rencontre_proposer(id, i).await?;
                            Ok("Rendez-vous proposé à la famille.".to_string())
                        });
                    })>"Proposer le rendez-vous"</Bouton>
                </div>
                <Selection id=format!("ori-renc-{id}-issue") libelle="Clôturer comme" valeur=issue options=vec![
                    ("faite".to_string(), "Faite".to_string()),
                    ("refusee".to_string(), "Refusée par la famille".to_string()),
                    ("impossible".to_string(), "Impossible".to_string()),
                ]/>
                <ChampTexte id=format!("ori-renc-{id}-faite") libelle="Date de la rencontre (si faite)" valeur=faite genre="date"/>
                <ChampTexte id=format!("ori-renc-{id}-motif") libelle="Motif (si refusée ou impossible)" valeur=motif/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let i = issue.get_untracked();
                        let f = NaiveDate::parse_from_str(faite.get_untracked().trim(), "%Y-%m-%d").ok();
                        let m = Some(motif.get_untracked().trim().to_string()).filter(|x| !x.is_empty());
                        ecriture.lancer(async move {
                            session::client().ori_rencontre_clore(id, &i, f, m.as_deref()).await?;
                            Ok("Rencontre clôturée.".to_string())
                        });
                    })>"Clôturer"</Bouton>
                </div>
            })}
        </details>
    }
}
