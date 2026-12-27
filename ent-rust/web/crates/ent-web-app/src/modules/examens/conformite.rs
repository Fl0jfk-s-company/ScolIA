//! Données des examens (EX16), `/web/examens/donnees` : ce que les examens conservent sur un élève, qui a lu ses
//! aménagements, les purges faites et le registre des traitements. Chaque partie suit le droit que le serveur exige.

use ent_web_ui::{Badge, EtatVide, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardeExamens;
use super::sujets_copies::{nom_de, personnel};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageDonneesExamens() -> impl IntoView {
    view! {
        <Title text="Données des examens"/>
        <GardeExamens titre="Données des examens" sous_titre="Ce qui est conservé, qui l'a consulté, ce qui a été purgé.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        {move || moteur.get().a("examens.session_gerer").then(|| view! { <DonneesEleve/> })}
        {move || moteur.get().a("conformite.lire").then(|| view! { <Purges/> <Registre/> })}
    }
}

fn libelle_rubrique(code: &str) -> String {
    let l = code.replace('_', " ");
    let mut c = l.chars();
    c.next()
        .map_or_else(String::new, |p| p.to_uppercase().chain(c).collect())
}

#[component]
fn DonneesEleve() -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section aria-labelledby="exa-don-eleve">
            <h2 id="exa-don-eleve" class="vs-section-titre">"Données d'un élève"</h2>
            <p class="texte-attenue">"Pour répondre à une demande d'accès d'une famille."</p>
            <RechercheEleve id="exa-don-recherche" libelle="Élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            {move || eleve.get().map(|(id, nom)| view! {
                <h3>{nom}</h3>
                <Rubriques eleve=id/>
                {moteur.get_untracked().a("conformite.lire").then(|| view! { <Lectures eleve=id/> })}
            })}
        </section>
    }
}

#[component]
fn Rubriques(eleve: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session_web::client().examens_donnees_eleve(eleve).await
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des données…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|r| view! { <li>{format!("{} : {}", libelle_rubrique(&r.rubrique), r.nombre)}</li> }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Lectures(eleve: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session_web::client()
            .examens_lectures_amenagement(eleve)
            .await
    });
    let agents = LocalResource::new(personnel);
    view! {
        <h4>"Qui a consulté ses aménagements"</h4>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune consultation enregistrée"/> }.into_any(),
            Some(Ok(l)) => {
                let noms = agents.get().unwrap_or_default();
                view! {
                    <ul>{l.into_iter().map(|x| view! { <li>{format!("{}, le {}", nom_de(&noms, x.lecteur_id), date_heure_paris(x.lu_le))}</li> }).collect_view()}</ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Purges() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session_web::client();
        Ok::<_, ent_web_api::ApiError>((
            c.examens_purges().await?,
            c.examens_sessions_liste().await?,
        ))
    });
    view! {
        <section aria-labelledby="exa-don-purges">
            <h2 id="exa-don-purges" class="vs-section-titre">"Purges des listes reçues"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des purges…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucune purge"/> }.into_any(),
                Some(Ok((l, sessions))) => view! {
                    <ul>{l.into_iter().map(|p| {
                        let titre = sessions.iter().find(|s| s.id == p.session_id)
                            .map_or_else(|| "Session archivée".to_string(), |s| s.titre.clone());
                        view! { <li>{format!("{titre} : {} candidat(s) et {} surveillant(s) supprimés le {}", p.candidats, p.surveillants, date_heure_paris(p.purgee_le))}</li> }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Registre() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session_web::client().examens_registre_traitements().await });
    view! {
        <section aria-labelledby="exa-don-registre">
            <h2 id="exa-don-registre" class="vs-section-titre">"Registre des traitements"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|t| view! {
                        <li class="jvs-ligne exa-ligne">
                            <h3 class="exa-ligne__titre">{t.table}</h3>
                            <p class="texte-attenue">{format!("Domaine : {}", t.domaine)}</p>
                            {t.donnees_personnelles.then(|| view! { <Badge libelle="Données personnelles" ton=TonEtat::Neutre/> })}
                            {t.sante.then(|| view! { <Badge libelle="Santé" ton=TonEtat::Mal/> })}
                            {t.export_portabilite.then(|| view! { <Badge libelle="Exportable" ton=TonEtat::Neutre/> })}
                        </li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}
