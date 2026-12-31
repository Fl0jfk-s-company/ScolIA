//! Socle 46, lot DEM5 : le tableau des instances, les délégations du conseil d'administration à la commission
//! permanente et la mise à l'agenda d'une séance.

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Squelette, Variante};
use leptos::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::modules::instances::{date_saisie, ADRESSE_CAMPAGNE_DELEGUES};
use crate::modules::instances_l28::poster;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les objets que le conseil d'un établissement public peut déléguer (code de l'éducation, R421-22).
const DELEGABLES: [(&str, &str); 5] = [
    ("sortie", "Sorties et voyages"),
    ("convention", "Conventions"),
    ("contrat", "Contrats et marchés"),
    ("projet_cvl", "Projets du CVL"),
    ("libre", "Autres questions"),
];

#[component]
pub fn TableauInstances(annee: Uuid) -> impl IntoView {
    let lignes =
        LocalResource::new(move || async move { session::client().instances_tableau(annee).await });
    view! {
        {move || match lignes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <h3>"Ce qui attend"</h3>
                <ul class="jvs-liste">{l.into_iter().map(|x| {
                    let reunions = match x.reunions_minimum {
                        Some(n) => format!("{} réunion(s) tenue(s) sur au moins {n}", x.reunions_tenues),
                        None => format!("{} réunion(s) tenue(s)", x.reunions_tenues),
                    };
                    view! {
                        <li class="pile carte">
                            <p><strong>{x.libelle}</strong></p>
                            <p>{format!("{reunions} · {} siège(s) vacant(s) · {} procès-verbal(aux) à approuver · {} acte(s) pas encore exécutoire(s)",
                                x.sieges_vacants, x.pv_a_approuver, x.actes_non_executoires)}</p>
                        </li>
                    }
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn DelegationsCa(instance: Uuid) -> impl IntoView {
    let actuelles = LocalResource::new(move || async move {
        session::client().instance_delegations(instance).await
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| actuelles.refetch()));
    view! {
        <section class="fgc-section" aria-label="Délégations à la commission permanente">
            <h2 class="vs-section-titre">"Délégations à la commission permanente"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match actuelles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actuelles.refetch())/> }.into_any(),
                Some(Ok(d)) => {
                    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = DELEGABLES
                        .iter()
                        .map(|(code, nom)| (*code, *nom, RwSignal::new(d.objets.iter().any(|o| o == code))))
                        .collect();
                    let jour = RwSignal::new(d.votee_le.map(|j| j.to_string()).unwrap_or_default());
                    let libres = RwSignal::new(d.libres);
                    let erreur = RwSignal::new(None::<String>);
                    let valeurs = cases.clone();
                    let soumettre = move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        let Ok(date) = date_saisie(&jour.get_untracked()) else {
                            return erreur.set(Some("Date au format AAAA-MM-JJ.".into()));
                        };
                        erreur.set(None);
                        let objets: Vec<&str> = valeurs.iter().filter(|c| c.2.get_untracked()).map(|c| c.0).collect();
                        poster(ecr, format!("/instances/{instance}/delegations"), json!({ "objets": objets, "votee_le": date, "libres": libres.get_untracked() }), "Délégations enregistrées.");
                    };
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <p>"La commission permanente ne vote que sur les objets cochés."</p>
                            {cases.into_iter().map(|(code, nom, coche)| view! { <Case id=format!("deleg-{code}") libelle=nom coche=coche/> }).collect_view()}
                            <Case id="deleg-libres" libelle="Ne pas appliquer cette règle (privé sous contrat, statuts différents)" coche=libres/>
                            <ChampTexte id="deleg-date" libelle="Votées par le conseil le" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true variante=Variante::Secondaire en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
pub fn AgendaSeance(seance: Uuid, ecr: Ecriture) -> impl IntoView {
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
            on_click=Callback::new(move |_| poster(ecr, format!("/seances/{seance}/agenda"), json!({}), "Réunion ajoutée à l'agenda."))>"Mettre à l'agenda"</Bouton>
    }
}

/// Où en est l'élection en classe, et ce qu'il reste à faire.
fn etape_en_classe(etat: &str) -> &'static str {
    match etat {
        "ouvert" => "À faire : recueillir les candidatures, puis les clore.",
        "clos" | "ecart" => {
            "À faire : voter, dépouiller, puis faire saisir les résultats par deux personnes."
        }
        "saisi" => "À faire : calculer les sièges.",
        "tirage_requis" => "À faire : départager l'égalité par tirage au sort.",
        "second_tour" => "À faire : ouvrir le second tour.",
        "calcule" => "À faire : proclamation par la direction ou la vie scolaire.",
        "proclame" => "Terminé : les délégués sont en fonction.",
        _ => "Scrutin annulé.",
    }
}

#[component]
pub fn MesScrutins() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mes_scrutins().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="fgc-section" aria-label="Délégués de classe">
                    <h2 class="vs-section-titre">"Délégués de classe"</h2>
                    <ul class="jvs-liste">{l.into_iter().map(|s| {
                        let id = s.id;
                        view! {
                            <li class="pile carte">
                                <p><strong>{s.classe.clone()}</strong>{format!(" · scrutin du {}", s.date_scrutin.format("%d/%m/%Y"))}</p>
                                {s.professeur_principal.then(|| view! {
                                    <p>{etape_en_classe(&s.etat)}</p>
                                    <p><a href=format!("{ADRESSE_CAMPAGNE_DELEGUES}/{id}")>"Mener l'élection"</a></p>
                                })}
                                {s.candidat.then(|| view! { <p>"Vous êtes candidat."</p> })}
                                {(!s.professeur_principal && !s.candidat && s.etat == "ouvert").then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours
                                        on_click=Callback::new(move |_| poster(ecr, format!("/mes-instances/scrutins/{id}/candidature"), json!({}), "Candidature enregistrée."))>"Je me porte candidat"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Les délégués de la classe, rappelés au conseil de classe ; rien à qui n'a pas le droit de les lire.
#[component]
pub fn DeleguesClasse(classe: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().classe_delegues(classe).await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <p>"Délégués de la classe : "{l.iter().map(|d| format!("{} ({})", d.nom, d.qualite)).collect::<Vec<_>>().join(", ")}</p>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
