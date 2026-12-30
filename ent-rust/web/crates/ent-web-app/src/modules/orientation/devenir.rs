//! Devenir des anciens élèves (OR9) : indicateurs agrégés (petits effectifs masqués), déduction depuis
//! l'affectation et les admissions, déclaration par le secrétariat, liste des anciens consentants.

use ent_web_api::IndicateurDevenirOri;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const SITUATIONS: [(&str, &str); 8] = [
    ("etudes_superieures", "Études supérieures"),
    ("lycee", "Lycée"),
    ("apprentissage", "Apprentissage"),
    ("emploi", "Emploi"),
    ("service_civique", "Service civique"),
    ("recherche", "En recherche"),
    ("autre", "Autre"),
    ("inconnue", "Inconnue"),
];

const NATURES: [(&str, &str); 2] = [
    (
        "recontact_intervention",
        "Recontact pour intervenir auprès des élèves",
    ),
    ("questionnaire_devenir", "Questionnaire sur le devenir"),
];

fn libelle_situation(c: &str) -> &'static str {
    SITUATIONS
        .iter()
        .find(|(k, _)| *k == c)
        .map_or("Autre", |(_, l)| *l)
}

#[component]
pub fn Devenir() -> impl IntoView {
    let indicateurs =
        LocalResource::new(|| async { session::client().ori_devenir_indicateurs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| indicateurs.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-dev">
            <h2 id="ori-dev" class="vs-section-titre">"Devenir des anciens élèves"</h2>
            <Alerte niveau=Niveau::Info titre="Les effectifs inférieurs à 5 sont masqués pour qu'aucun ancien élève ne soit identifiable. Aucun total n'est affiché."/>
            {move || match indicateurs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| indicateurs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun devenir connu" message="Déduisez le devenir des affectations et admissions, ou déclarez-le élève par élève."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|i| view! { <Indicateur i=i/> }).collect_view()}</ul> }.into_any(),
            }}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let d = session::client().ori_devenir_deduire().await?;
                        Ok(format!(
                            "Devenir déduit : {} depuis l'affectation, {} depuis les admissions.",
                            d.depuis_affectation, d.depuis_admission
                        ))
                    });
                })>"Déduire depuis l'affectation et les admissions"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let q = session::client().ori_questionnaire_envoyer().await?;
                        Ok(format!("Questionnaire envoyé à {} ancien(s) consentant(s) ; {} sans envoi (sans adresse ou déjà sollicité).", q.envoyes, q.ignores))
                    });
                })>"Envoyer le questionnaire aux anciens consentants"</Bouton>
            </div>
        </section>
        <Declaration ecriture=ecriture/>
        <Consentants/>
    }
}

#[component]
fn Indicateur(i: IndicateurDevenirOri) -> impl IntoView {
    view! {
        <li>
            {libelle_situation(&i.situation)} " : "
            {match i.effectif {
                Some(n) => n.to_string(),
                None => "moins de 5".to_string(),
            }}
        </li>
    }
}

#[component]
fn Declaration(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let situation = RwSignal::new("etudes_superieures".to_string());
    let formation = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let connu = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e {
                Some((id, _)) => session::client().ori_devenir(id).await.ok().flatten(),
                None => None,
            }
        }
    });
    let options: Vec<(String, String)> = SITUATIONS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section class="fgc-section" aria-labelledby="ori-dev-decl">
            <h2 id="ori-dev-decl" class="vs-section-titre">"Déclarer le devenir d'un ancien élève"</h2>
            <ChoixEleve id="ori-dev-eleve".to_string() choisi=eleve/>
            {move || connu.get().flatten().map(|d| view! {
                <p>
                    "Déjà connu : " {libelle_situation(&d.situation)}
                    {d.formation.clone().map(|f| view! { " (" {f} ")" })}
                    " — source : " {d.source.clone()}
                    {d.efface.then_some(" — effacé")}
                </p>
            })}
            <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let Some((id, _)) = eleve.get_untracked() else { return };
                let s = situation.get_untracked();
                let f = formation.get_untracked().trim().to_string();
                let u = uai.get_untracked().trim().to_uppercase();
                ecriture.lancer(async move {
                    session::client()
                        .ori_devenir_declarer(id, &s, (!f.is_empty()).then_some(f.as_str()), (!u.is_empty()).then_some(u.as_str()))
                        .await?;
                    Ok("Devenir enregistré.".to_string())
                });
            }>
                <Selection id="ori-dev-situation" libelle="Situation" valeur=situation options=options/>
                <ChampTexte id="ori-dev-formation" libelle="Formation (facultatif)" valeur=formation/>
                <ChampTexte id="ori-dev-uai" libelle="UAI de l'établissement d'accueil (facultatif)" valeur=uai/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn Consentants() -> impl IntoView {
    let nature = RwSignal::new(NATURES[0].0.to_string());
    let liste = LocalResource::new(move || {
        let n = nature.get();
        async move { session::client().ori_anciens_consentants(&n).await }
    });
    let options: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section class="fgc-section" aria-labelledby="ori-dev-cons">
            <h2 id="ori-dev-cons" class="vs-section-titre">"Anciens élèves consentants"</h2>
            <p>"Seuls les anciens qui ont donné leur accord peuvent être recontactés ; chacun peut le retirer à tout moment."</p>
            <Selection id="ori-dev-nature" libelle="Pour" valeur=nature options=options/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun consentant" message="Aucun ancien élève n'a donné son accord pour cet usage."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|a| view! { <li>{a.nom} " " {a.prenom}</li> }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}
