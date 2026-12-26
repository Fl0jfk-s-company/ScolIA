//! **Projets de l'année** (`/web/competences/projets`, socle 22, C3) : EPI, accompagnement personnalisé, parcours
//! avenir, citoyen, santé, éducation artistique. Déclarer avec les cours porteurs, rattacher des élèves, clore.

use chrono::NaiveDate;
use ent_types::structure_cours::CoursDto;
use ent_web_api::competences_c3c::{NouveauProjet, Projet, Rattachement};
use ent_web_api::ApiError;
use ent_web_ui::{
    Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE: &str = "/web/competences/projets";

const NATURES: [(&str, &str); 7] = [
    ("epi", "EPI"),
    ("ap", "Accompagnement personnalisé"),
    ("parcours_avenir", "Parcours Avenir"),
    ("parcours_citoyen", "Parcours citoyen"),
    ("peac", "Éducation artistique et culturelle"),
    ("parcours_sante", "Parcours santé"),
    ("autre", "Autre projet"),
];

fn libelle_nature(n: &str) -> &'static str {
    NATURES.iter().find(|x| x.0 == n).map_or("Projet", |x| x.1)
}

fn jour(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
}

#[component]
pub fn PageProjets() -> impl IntoView {
    let cours = LocalResource::new(|| async {
        session::client().cours_structure(None, false, false).await
    });
    view! {
        <Title text="Projets de l'année"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Projets de l'année".to_string()
            sous_titre="EPI, accompagnement personnalisé, parcours : ce que chaque élève a vécu.".to_string()
        />
        {move || match cours.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cours.refetch())/> }.into_any(),
            Some(Ok(c)) => match c.first().map(|x| x.annee_id) {
                None => view! { <EtatVide titre="Aucun cours" message="Les cours de l'année sont à créer avant les projets."/> }.into_any(),
                Some(annee) => view! { <Projets annee=annee cours=StoredValue::new(c)/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Projets(annee: Uuid, cours: StoredValue<Vec<CoursDto>>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let declare = Signal::derive(move || moteur.get().a("competences.projet_declare"));
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().proj_annee(annee).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des projets…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun projet" message="Aucun projet n'est déclaré cette année."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|p| view! { <li><UnProjet p=p cours=cours ecriture=ecriture declare=declare/></li> }).collect_view()}</ul>
            }.into_any(),
        }}
        {move || declare.get().then(|| view! { <Declarer annee=annee cours=cours ecriture=ecriture/> })}
    }
}

#[component]
fn UnProjet(
    p: Projet,
    cours: StoredValue<Vec<CoursDto>>,
    ecriture: Ecriture,
    declare: Signal<bool>,
) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let id = p.id;
    let porteurs = cours.with_value(|c| {
        c.iter()
            .filter(|x| p.cours_ids.contains(&x.id))
            .map(|x| format!("{} ({})", x.libelle, x.cible_code))
            .collect::<Vec<_>>()
            .join(", ")
    });
    let periode = match p.au {
        Some(au) => format!(
            "du {} au {}",
            p.du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        ),
        None => format!("depuis le {}", p.du.format("%d/%m/%Y")),
    };
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let clos = p.au.is_some();
    let du = p.du;
    view! {
        <p><strong>{p.intitule.clone()}</strong>{format!(" — {}, {periode}", libelle_nature(&p.nature))}</p>
        {(!porteurs.is_empty()).then(|| view! { <p class="texte-attenue">{porteurs}</p> })}
        <details>
            <summary>"Rattacher un élève"</summary>
            <RechercheEleve id=format!("prj-el-{id}") libelle="Élève" on_choisir=Callback::new(move |v| choisi.set(Some(v)))/>
            {move || choisi.get().map(|(eleve, nom)| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let r = Rattachement { projet_id: id, eleve_id: eleve, du, au: None };
                    ecriture.lancer(async move {
                        session::client().proj_rattacher(&r).await?;
                        choisi.set(None);
                        Ok("Élève rattaché.".to_string())
                    });
                })>{format!("Rattacher {nom}")}</Bouton>
            })}
        </details>
        {move || (!clos && declare.get()).then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Clore aujourd'hui"</Bouton>
            <Confirmation
                ouvert=confirmer
                id=format!("prj-clore-{id}")
                titre="Clore ce projet ?"
                message="La clôture est définitive : le projet et les rattachements s'arrêtent à la date du jour."
                libelle_confirmer="Clore"
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().proj_clore(id, aujourdhui()).await?;
                        Ok("Projet clos à la date du jour.".to_string())
                    });
                })
            />
        })}
    }
}

#[component]
fn Declarer(annee: Uuid, cours: StoredValue<Vec<CoursDto>>, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("epi".to_string());
    let intitule = RwSignal::new(String::new());
    let thematique = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let coches: Vec<(Uuid, String, RwSignal<bool>)> = cours.with_value(|c| {
        c.iter()
            .map(|x| {
                (
                    x.id,
                    format!("{} ({})", x.libelle, x.cible_code),
                    RwSignal::new(false),
                )
            })
            .collect()
    });
    let coches = StoredValue::new(coches);
    let envoyer = move |_| {
        let Some(debut) = jour(&du.get_untracked()) else {
            erreur.set(Some("Indiquez la date de début.".to_string()));
            return;
        };
        let texte_fin = au.get_untracked();
        let fin = jour(&texte_fin);
        if !texte_fin.trim().is_empty() && !fin.is_some_and(|f| f >= debut) {
            erreur.set(Some("La date de fin suit la date de début.".to_string()));
            return;
        }
        if intitule.get_untracked().trim().is_empty() {
            erreur.set(Some("Donnez un intitulé.".to_string()));
            return;
        }
        erreur.set(None);
        let p = NouveauProjet {
            annee_id: annee,
            nature: nature.get_untracked(),
            thematique: Some(thematique.get_untracked().trim().to_string())
                .filter(|t| !t.is_empty()),
            intitule: intitule.get_untracked().trim().to_string(),
            description: description.get_untracked().trim().to_string(),
            du: debut,
            au: fin,
            cours_ids: coches.with_value(|c| {
                c.iter()
                    .filter(|x| x.2.get_untracked())
                    .map(|x| x.0)
                    .collect()
            }),
        };
        ecriture.lancer(async move {
            session::client().proj_declarer(&p).await?;
            Ok::<_, ApiError>("Projet déclaré.".to_string())
        });
    };
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    view! {
        <details>
            <summary>"Déclarer un projet"</summary>
            <Selection id="prj-nature".to_string() libelle="Nature".to_string() valeur=nature options=natures/>
            <ChampTexte id="prj-intitule".to_string() libelle="Intitulé".to_string() valeur=intitule/>
            <ChampTexte id="prj-theme".to_string() libelle="Thématique (facultatif)".to_string() valeur=thematique/>
            <ZoneTexte id="prj-desc".to_string() libelle="Description (facultatif)".to_string() valeur=description/>
            <ChampTexte id="prj-du".to_string() libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="prj-au".to_string() libelle="Au (facultatif)".to_string() valeur=au genre="date" erreur=Signal::derive(move || erreur.get())/>
            <fieldset>
                <legend>"Cours porteurs"</legend>
                {coches.get_value().into_iter().map(|(id, libelle, c)| view! {
                    <Case id=format!("prj-c-{id}") libelle=libelle coche=c/>
                }).collect_view()}
            </fieldset>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Déclarer"</Bouton>
        </details>
    }
}
