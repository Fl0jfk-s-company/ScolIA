//! **Pré-contrôle avant le LSU** (`/web/competences/pre-controle`, socle 22, lot C8a) : ce qui manquera à la saisie
//! d'une classe pour une période, avec l'écran ou le champ qui le corrige. Le serveur décide de tout.

use std::collections::HashMap;

use ent_types::evaluations::PeriodeNotesDto;
use ent_web_api::competences_c8a::{ElementsTravailles, ManqueMatiere, PreControle};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{Bouton, EnTetePage, EtatVide, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE: &str = "/web/competences/pre-controle";

fn resume(p: &PreControle) -> String {
    let sans_syntheses = p
        .matieres
        .iter()
        .filter(|m| m.syntheses_manquantes > 0)
        .count();
    let sans_elements = p
        .matieres
        .iter()
        .filter(|m| m.elements_travailles_absents)
        .count();
    format!(
        "{} élève(s). {} sans INE, {} matière(s) sans éléments travaillés, {} avec des synthèses manquantes, {} projet(s) sans élève.",
        p.effectif,
        p.sans_ine.len(),
        sans_elements,
        sans_syntheses,
        p.projets_sans_eleves.len(),
    )
}

#[component]
pub fn PagePreControle() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        let classes = c.classes(aujourdhui()).await?;
        let periodes = c.periodes_notes().await?;
        Ok::<_, ApiError>((classes, periodes))
    });
    view! {
        <Title text="Pré-contrôle LSU"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Pré-contrôle avant le LSU".to_string()
            sous_titre="Ce qu'il reste à compléter avant de saisir ou d'exporter.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((c, p))) => view! { <Choix classes=c periodes=p/> }.into_any(),
        }}
    }
}

#[component]
fn Choix(classes: Vec<ClasseApi>, periodes: Vec<PeriodeNotesDto>) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let jour = aujourdhui();
    let periode = RwSignal::new(
        periodes
            .iter()
            .find(|p| p.date_debut <= jour && jour <= p.date_fin)
            .or_else(|| periodes.last())
            .map(|p| p.id.to_string())
            .unwrap_or_default(),
    );
    let options_classes: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une classe…".to_string()))
            .chain(
                classes
                    .iter()
                    .map(|c| (c.id.to_string(), c.libelle.clone())),
            )
            .collect();
    let options_periodes: Vec<(String, String)> = periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect();
    provide_context(StoredValue::new(options_classes.clone()));
    view! {
        <Selection id="pc-classe".to_string() libelle="Classe".to_string() valeur=classe options=options_classes/>
        <Selection id="pc-periode".to_string() libelle="Période".to_string() valeur=periode options=options_periodes/>
        {move || match (Uuid::parse_str(&classe.get()), Uuid::parse_str(&periode.get())) {
            (Ok(c), Ok(p)) => view! { <Resultat classe=c periode=p/> }.into_any(),
            _ => view! { <EtatVide titre="Choisissez une classe" message="Le contrôle se fait pour une classe et une période."/> }.into_any(),
        }}
    }
}

#[component]
fn Resultat(classe: Uuid, periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async move { session::client().cmp_pre_controle(classe, periode).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Textes en cours, par matière : enregistrer une matière relit la page et ne doit pas effacer les autres.
    let brouillons = StoredValue::new(HashMap::<Uuid, String>::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Contrôle en cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(p)) => {
                let completer = p.peut_completer;
                let texte = resume(&p);
                let avec_elements: Vec<ManqueMatiere> = p.matieres.iter().filter(|m| m.elements_travailles_absents).cloned().collect();
                let avec_syntheses: Vec<ManqueMatiere> = p.matieres.iter().filter(|m| m.syntheses_manquantes > 0).cloned().collect();
                view! {
                    <p>{texte}</p>
                    <p><a href=format!("/web/api/competences/pre-controle/export?classe_id={classe}&periode_id={periode}") download>"Tableau d'aide à la saisie du LSU (CSV)"</a></p>
                    {(!p.sans_ine.is_empty()).then(|| view! {
                        <section class="classe-section">
                            <h2>"Élèves sans INE"</h2>
                            <ul>{p.sans_ine.iter().map(|e| view! {
                                <li><a href=format!("/web/eleves/{}", e.eleve_id)>{format!("{} {}", e.prenom, e.nom)}</a></li>
                            }).collect_view()}</ul>
                        </section>
                    })}
                    {(!avec_syntheses.is_empty()).then(|| view! {
                        <section class="classe-section">
                            <h2>"Synthèses manquantes"</h2>
                            <ul>{avec_syntheses.into_iter().map(|m| view! {
                                <li>{format!("{} : {} élève(s)", m.matiere_libelle, m.syntheses_manquantes)}</li>
                            }).collect_view()}</ul>
                            {if completer {
                                let relancer = Callback::new(move |_| ecriture.lancer(async move {
                                    let n = session::client().cmp_relancer(classe, periode).await?;
                                    Ok(format!("{n} professeur(s) prévenu(s)."))
                                }));
                                view! {
                                    <p><a href="/web/competences/saisie">"Saisir les synthèses d'un cours"</a></p>
                                    <Bouton on_click=relancer>"Relancer les professeurs"</Bouton>
                                }.into_any()
                            } else {
                                view! { <p>"À demander aux professeurs de ces matières."</p> }.into_any()
                            }}
                        </section>
                    })}
                    {(!avec_elements.is_empty()).then(|| view! {
                        <section class="classe-section">
                            <h2>"Éléments du programme travaillés"</h2>
                            <ul>{avec_elements.into_iter().map(|m| view! {
                                <li>{if completer {
                                    view! { <Elements classe=classe periode=periode matiere=m ecriture=ecriture brouillons=brouillons/> }.into_any()
                                } else {
                                    m.matiere_libelle.into_any()
                                }}</li>
                            }).collect_view()}</ul>
                            {(!completer).then(|| view! { <p>"À demander aux professeurs de ces matières."</p> })}
                        </section>
                    })}
                    {(!p.projets_sans_eleves.is_empty()).then(|| view! {
                        <section class="classe-section">
                            <h2>"Projets sans élève"</h2>
                            <ul>{p.projets_sans_eleves.iter().map(|t| view! { <li>{t.clone()}</li> }).collect_view()}</ul>
                            {completer.then(|| view! { <p><a href="/web/competences/projets">"Rattacher des élèves aux projets"</a></p> })}
                        </section>
                    })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Elements(
    classe: Uuid,
    periode: Uuid,
    matiere: ManqueMatiere,
    ecriture: Ecriture,
    brouillons: StoredValue<HashMap<Uuid, String>>,
) -> impl IntoView {
    let id = matiere.matiere_id;
    let repris = brouillons.with_value(|b| b.get(&id).cloned().unwrap_or_default());
    let ouvert = !repris.is_empty();
    let texte = RwSignal::new(repris);
    Effect::new(move |_| {
        let t = texte.get();
        brouillons.update_value(|b| {
            b.insert(id, t);
        });
    });
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() || t.chars().count() > 600 {
            erreur.set(Some("Écrivez de 1 à 600 caractères.".to_string()));
            return;
        }
        erreur.set(None);
        let corps = ElementsTravailles {
            classe_id: classe,
            matiere_id: id,
            periode_id: periode,
            texte: t,
            version_attendue: None,
        };
        ecriture.lancer(async move {
            session::client().cmp_elements_travailles(&corps).await?;
            Ok("Éléments travaillés enregistrés.".to_string())
        });
    };
    // CMP-144 : reprendre le texte d'une autre classe, puis l'ajuster.
    let classes = use_context::<StoredValue<Vec<(String, String)>>>()
        .map(|c| c.get_value())
        .unwrap_or_default()
        .into_iter()
        .filter(|(v, _)| *v != classe.to_string())
        .collect::<Vec<_>>();
    let autre = RwSignal::new(String::new());
    let reprendre = Callback::new(move |_| {
        let Ok(source) = Uuid::parse_str(&autre.get_untracked()) else {
            erreur.set(Some("Choisissez la classe à reprendre.".to_string()));
            return;
        };
        leptos::task::spawn_local(async move {
            match session::client()
                .cmp_elements_de_classe(source, periode)
                .await
            {
                Ok(l) => match l.into_iter().find(|t| t.matiere_id == id) {
                    Some(t) => {
                        erreur.set(None);
                        texte.set(t.texte);
                    }
                    None => erreur.set(Some(
                        "Cette classe n'a rien de saisi pour cette matière.".to_string(),
                    )),
                },
                Err(_) => erreur.set(Some(
                    "Lecture impossible : vous n'enseignez peut-être pas à cette classe."
                        .to_string(),
                )),
            }
        });
    });
    view! {
        <details open=ouvert>
            <summary>{matiere.matiere_libelle.clone()}</summary>
            <Selection id=format!("pc-rep-{id}") libelle="Reprendre d'une autre classe".to_string() valeur=autre options=classes/>
            <Bouton variante=Variante::Secondaire on_click=reprendre>"Reprendre le texte"</Bouton>
            <ZoneTexte
                id=format!("pc-el-{id}")
                libelle="Ce qui a été travaillé sur la période".to_string()
                valeur=texte
                erreur=Signal::derive(move || erreur.get())
            />
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
        </details>
    }
}
