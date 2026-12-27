//! `/web/postbac/colles` : les colles du jour du colleur (droit `cpge.colles`) ou de la coordination (`postbac.cpge`) : liste,
//! note ou absence de chaque étudiant du trinôme (chaque saisie ajoute une version), report motivé, heures du mois.
//! Le serveur ne rend à un colleur que ses propres colles et ses propres heures.

use chrono::NaiveDate;
use ent_web_api::{ApiError, Choix, Colle};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    debut_de_mois, duree, heure_paris, libelle_etat_colle, note_depuis, texte_note, ton_colle,
};
use super::{etiquette, options};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_MES_COLLES: &str = "/web/postbac/colles";

#[component]
pub fn PageMesColles() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mes colles"/>
        <EnTetePage
            surtitre="Enseignement".to_string()
            titre="Mes colles".to_string()
            sous_titre="Vos colles du jour, les notes et les heures du mois.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let refs = LocalResource::new(|| async { session::client().postbac_references().await });
    view! {
        {move || match refs.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de tenir des colles."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <Colles matieres=r.matieres agents=r.agents/> }.into_any(),
        }}
    }
}

#[component]
fn Colles(matieres: Vec<Choix>, agents: Vec<Choix>) -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let liste = LocalResource::new(move || {
        let j = jour.get();
        async move {
            match j.trim().parse::<NaiveDate>() {
                Ok(d) => session::client().cpge_colles(d).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let (m, a) = (matieres.clone(), agents.clone());
    view! {
        <RetourEcriture ecriture=ecr/>
        <p><a class="ui-btn ui-btn--secondaire" href=ent_web_api::adresse_mon_planning_colleur() download="mes-colles.pdf">"Imprimer mes colles à venir (PDF)"</a></p>
        <section class="fgc-section" aria-labelledby="co-jour">
            <h2 id="co-jour" class="vs-section-titre">"Colles du jour"</h2>
            <ChampTexte id="co-date" libelle="Jour" valeur=jour aide="AAAA-MM-JJ"/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune colle" message="Aucune colle publiée ce jour-là."/> }.into_any(),
                Some(Ok(l)) => {
                    let (m, a) = (m.clone(), a.clone());
                    l.into_iter().map(|c| view! { <UneColle colle=c matieres=m.clone() agents=a.clone() ecriture=ecr/> }).collect_view().into_any()
                }
            }}
        </section>
        <Heures agents=agents/>
    }
}

#[component]
fn UneColle(
    colle: Colle,
    matieres: Vec<Choix>,
    agents: Vec<Choix>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = colle.id;
    let ouverte = matches!(colle.etat.as_str(), "prevue" | "faite");
    view! {
        <article class="pile carte">
            <h3>
                {etiquette(&matieres, colle.matiere_id)}" · "{heure_paris(colle.creneau_debut)}" · "{duree(i64::from(colle.duree_minutes))}" "
                <Badge libelle=libelle_etat_colle(&colle.etat) ton=ton_colle(&colle.etat)/>
            </h3>
            <p>"Colleur : "{etiquette(&agents, colle.colleur_agent_id)}</p>
            {ouverte.then(|| view! { <Notes colle=id ecriture=ecriture/> })}
            {(colle.etat == "prevue").then(|| view! { <Report colle=id ecriture=ecriture/> })}
        </article>
    }
}

#[component]
fn Notes(colle: Uuid, ecriture: Ecriture) -> impl IntoView {
    let notes =
        LocalResource::new(move || async move { session::client().cpge_notes_colle(colle).await });
    let eleve = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let absent = RwSignal::new(false);
    let appreciation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let membres =
        LocalResource::new(
            move || async move { session::client().cpge_membres_colle(colle).await },
        );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'étudiant.".to_string()));
            return;
        };
        let est_absent = absent.get_untracked();
        let n = match note_depuis(&note.get_untracked()) {
            Ok(n) => n,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        if est_absent && n.is_some() {
            erreur.set(Some("Un absent n'a pas de note.".to_string()));
            return;
        }
        if !est_absent && n.is_none() {
            erreur.set(Some("Indiquez une note ou cochez « absent ».".to_string()));
            return;
        }
        erreur.set(None);
        let a = appreciation.get_untracked();
        ecriture.lancer(async move {
            let v = session::client()
                .cpge_noter_colle(colle, e, n, est_absent, &a)
                .await?;
            Ok(format!("Note enregistrée (version {v})."))
        });
    };
    view! {
        <div>
            {move || match (notes.get(), membres.get()) {
                (Some(Ok(l)), Some(Ok(m))) if !l.is_empty() => view! {
                    <ul>{l.into_iter().map(|n| view! {
                        <li>{etiquette(&m, n.eleve_id)}" : "{if n.absent { "absent".to_string() } else { n.note.map(texte_note).unwrap_or_default() }}
                            {n.appreciation.map(|a| format!(" — {a}"))}" (version "{n.version}")"</li>
                    }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                {move || match membres.get() {
                    Some(Ok(m)) => view! { <Selection id=format!("co-el-{colle}") libelle="Étudiant" valeur=eleve options=options(&m) requis=true/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                    None => view! { <Squelette lignes=1 libelle="Chargement du trinôme…"/> }.into_any(),
                }}
                <ChampTexte id=format!("co-note-{colle}") libelle="Note sur 20" valeur=note inputmode="decimal" aide="Au quart de point ; vide si absent."/>
                <label class="fgc-case">
                    <input type="checkbox" prop:checked=move || absent.get() on:change=move |ev| absent.set(event_target_checked(&ev))/>
                    " Absent"
                </label>
                <ChampTexte id=format!("co-app-{colle}") libelle="Appréciation" valeur=appreciation aide="Facultatif."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la note"</Bouton>
                </div>
            </form>
        </div>
    }
}

#[component]
fn Report(colle: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            erreur.set(Some("Le motif du report est obligatoire.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .cpge_reporter_colle(colle, m.trim())
                .await?;
            Ok("Colle reportée : le trinôme est prévenu par l'état de la colle.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Reporter cette colle"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("co-motif-{colle}") libelle="Motif" valeur=motif requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Reporter"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Heures(agents: Vec<Choix>) -> impl IntoView {
    let mois = debut_de_mois(aujourdhui());
    let liste =
        LocalResource::new(move || async move { session::client().cpge_heures(mois).await });
    view! {
        <section class="fgc-section" aria-labelledby="co-heures">
            <h2 id="co-heures" class="vs-section-titre">{format!("Heures de colle, mois du {mois}")}</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune heure" message="Une heure est comptée quand une colle est notée."/> }.into_any(),
                Some(Ok(l)) => {
                    let a = agents.clone();
                    view! {
                        <ul>{l.into_iter().map(|h| view! {
                            <li>{etiquette(&a, h.colleur_agent_id)}" : "<strong>{duree(h.minutes)}</strong>" ("{h.colles}" colle(s))"</li>
                        }).collect_view()}</ul>
                    }.into_any()
                }
            }}
        </section>
    }
}
