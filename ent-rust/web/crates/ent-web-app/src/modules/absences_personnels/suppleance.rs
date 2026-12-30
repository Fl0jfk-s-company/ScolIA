//! Suppléance d'une absence longue (ABP-180, 181, 239) : demander un suppléant à l'employeur (rectorat,
//! diocèse, IA-IPR), consigner sa réponse, nommer le suppléant sur chacun des services, et lire où en est le
//! remplacement. Aucune nature ni motif n'apparaît ici.

use chrono::NaiveDate;
use ent_types::absences_personnels::{
    DemandeSuppleanceDto, DemanderSuppleanceBody, NommerSuppleantAbsenceBody, ReponseSuppleanceBody,
};
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_suppleance::{libelle_demande, libelle_etape, DESTINATAIRES, ISSUES};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn paires(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, t)| ((*c).to_string(), (*t).to_string()))
        .collect()
}

#[component]
pub fn OngletSuppleance(id: Uuid, agent_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().absp_etat_remplacement(id).await }
    });
    let demandes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().absp_demandes_suppleance(id).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || etat.get().and_then(Result::ok).flatten().map(|e| view! {
            <p class="absp-etape" role="status"><strong>"Remplacement : "</strong>{libelle_etape(&e.etape, e.a_partir_du)}</p>
        })}
        <section class="absp-section" aria-labelledby="absp-sup-demandes">
            <h3 id="absp-sup-demandes" class="vs-section-titre">"Demandes à l'employeur"</h3>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let en_cours = l.iter().any(|d| matches!(d.etat.as_str(), "demandee" | "proposee"));
                    view! {
                        {if l.is_empty() {
                            view! { <EtatVide titre="Aucune demande" message="Aucun suppléant n'a encore été demandé pour cette absence."/> }.into_any()
                        } else {
                            view! { <ul class="ui-liste">{l.into_iter().map(|d| view! { <LigneDemande d=d ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                        }}
                        {(!en_cours).then(|| view! { <NouvelleDemande id=id ecriture=ecriture/> })}
                    }.into_any()
                }
            }}
        </section>
        <Nommer id=id agent_id=agent_id ecriture=ecriture/>
    }
}

#[component]
fn NouvelleDemande(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let destinataire = RwSignal::new("rectorat".to_string());
    let reference = RwSignal::new(String::new());
    let souhaitee = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let r = reference.get_untracked();
        let corps = DemanderSuppleanceBody {
            destinataire: destinataire.get_untracked(),
            reference: (!r.trim().is_empty()).then(|| r.trim().to_string()),
            souhaitee_du: date(&souhaitee.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .absp_demander_suppleance(id, &corps)
                .await?;
            Ok("Demande de suppléance consignée.".to_string())
        });
    };
    view! {
        <form class="absp-formulaire" on:submit=envoyer novalidate=true>
            <Selection id="absp-sup-destinataire" libelle="Demandé à" valeur=destinataire options=paires(DESTINATAIRES)/>
            <ChampTexte id="absp-sup-reference" libelle="Référence du dossier (facultatif)" valeur=reference/>
            <ChampTexte id="absp-sup-souhaitee" libelle="Suppléant attendu à partir du (facultatif)" genre="date" valeur=souhaitee/>
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Consigner la demande"</Bouton>
        </form>
    }
}

#[component]
fn LigneDemande(d: DemandeSuppleanceDto, ecriture: Ecriture) -> impl IntoView {
    let texte = libelle_demande(&d);
    let ouverte = d.etat == "demandee";
    let id = d.id;
    view! {
        <li class="ui-liste__element">
            <p>{texte}</p>
            {ouverte.then(|| view! { <Reponse demande=id ecriture=ecriture/> })}
        </li>
    }
}

#[component]
fn Reponse(demande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let issue = RwSignal::new("proposee".to_string());
    let agent = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let annuaire = LocalResource::new(|| async { session::client().absp_annuaire().await });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let i = issue.get_untracked();
        let proposee = i == "proposee";
        let choisi = Uuid::parse_str(&agent.get_untracked()).ok();
        if proposee && choisi.is_none() {
            erreur.set(Some(
                "Choisissez le suppléant proposé (créez d'abord sa fiche s'il est nouveau).".into(),
            ));
            return;
        }
        erreur.set(None);
        let corps = ReponseSuppleanceBody {
            issue: i,
            suppleant_agent_id: if proposee { choisi } else { None },
            suppleant_du: if proposee {
                date(&du.get_untracked())
            } else {
                None
            },
        };
        ecriture.lancer(async move {
            session::client()
                .absp_repondre_suppleance(demande, &corps)
                .await?;
            Ok("Réponse de l'employeur consignée.".to_string())
        });
    };
    view! {
        <form class="absp-formulaire" on:submit=envoyer novalidate=true>
            <Selection id=format!("absp-sup-issue-{demande}") libelle="Réponse" valeur=issue options=paires(ISSUES)/>
            {move || (issue.get() == "proposee").then(|| {
                let mut o = vec![(String::new(), "Choisir…".to_string())];
                if let Some(Ok(l)) = annuaire.get() {
                    o.extend(l.into_iter().map(|a| (a.agent_id.to_string(), a.nom_affiche)));
                }
                view! {
                    <Selection id=format!("absp-sup-agent-{demande}") libelle="Suppléant proposé" valeur=agent options=o/>
                    <ChampTexte id=format!("absp-sup-du-{demande}") libelle="Disponible à partir du" genre="date" valeur=du/>
                }
            })}
            {move || erreur.get().map(|e| view! { <p class="absp-erreur" role="alert">{e}</p> })}
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Consigner la réponse"</Bouton>
        </form>
    }
}

#[component]
fn Nommer(id: Uuid, agent_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let service = RwSignal::new(String::new());
    let suppleant = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let services = LocalResource::new(move || async move {
        session::client()
            .repartition_services(None, "ouvert", false)
            .await
            .map(|r| {
                r.services
                    .into_iter()
                    .filter(|s| s.intervenants.iter().any(|i| i.agent_id == agent_id))
                    .collect::<Vec<_>>()
            })
    });
    let annuaire = LocalResource::new(|| async { session::client().absp_annuaire().await });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(s), Ok(a), Some(d)) = (
            Uuid::parse_str(&service.get_untracked()),
            Uuid::parse_str(&suppleant.get_untracked()),
            date(&du.get_untracked()),
        ) else {
            erreur.set(Some(
                "Choisissez le service, le suppléant et la date de début.".into(),
            ));
            return;
        };
        erreur.set(None);
        let corps = NommerSuppleantAbsenceBody {
            service_id: s,
            agent_id: a,
            du: d,
            au: date(&au.get_untracked()),
        };
        ecriture.lancer(async move {
            let n = session::client().absp_nommer_suppleant(id, &corps).await?;
            let mut t = format!("Suppléant nommé : {} séance(s) passée(s) au suppléant.", n.seances_supplees);
            if n.seances_deja_repondues > 0 {
                t.push_str(&format!(
                    " {} séance(s) déjà couverte(s) autrement restent à lever si le suppléant les reprend.",
                    n.seances_deja_repondues
                ));
            }
            Ok(t)
        });
    };
    view! {
        <section class="absp-section" aria-labelledby="absp-sup-nommer">
            <h3 id="absp-sup-nommer" class="vs-section-titre">"Nommer le suppléant"</h3>
            {move || match services.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des services…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| services.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun service" message="Cette personne n'a aucun service d'enseignement ouvert à reprendre."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let mut choix_service = vec![(String::new(), "Choisir…".to_string())];
                    choix_service.extend(l.into_iter().map(|s| (s.id.to_string(), s.code.map_or(s.matiere_libelle.clone(), |c| format!("{} ({c})", s.matiere_libelle)))));
                    let mut choix_agent = vec![(String::new(), "Choisir…".to_string())];
                    if let Some(Ok(a)) = annuaire.get() {
                        choix_agent.extend(a.into_iter().filter(|a| a.agent_id != agent_id).map(|a| (a.agent_id.to_string(), a.nom_affiche)));
                    }
                    view! {
                        <form class="absp-formulaire" on:submit=envoyer novalidate=true>
                            <Selection id="absp-nom-service" libelle="Service à reprendre" valeur=service options=choix_service/>
                            <Selection id="absp-nom-agent" libelle="Suppléant" valeur=suppleant options=choix_agent/>
                            <ChampTexte id="absp-nom-du" libelle="À partir du" genre="date" valeur=du requis=true/>
                            <ChampTexte id="absp-nom-au" libelle="Jusqu'au (vide : au retour)" genre="date" valeur=au/>
                            {move || erreur.get().map(|e| view! { <p class="absp-erreur" role="alert">{e}</p> })}
                            <Bouton soumettre=true en_cours=ecriture.en_cours>"Nommer"</Bouton>
                        </form>
                    }.into_any()
                }
            }}
        </section>
    }
}
