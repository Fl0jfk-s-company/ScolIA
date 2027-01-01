//! Indicateurs collectifs d'activité des personnels (R-PI21, R-PI41), sur la page « Mon activité » : chacun voit lesquels sont
//! activés ; la direction atteste l'information (et la consultation du CSE), active, et lit les valeurs collectives.

use chrono::NaiveDate;
use ent_types::pilotage::{ActiviteIndicateurDto, AttesterActiviteBody};
use ent_web_ui::{Badge, Bouton, ChampTexte, Confirmation, Selection, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(super) fn libelle_nature(code: &str) -> &'static str {
    match code {
        "information" => "information des personnels",
        "consultation_cse" => "consultation du CSE",
        "consultation_instance" => "consultation d'une instance",
        _ => "acte",
    }
}

#[component]
pub fn ActivitePersonnels() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pil_activite_liste().await }
    });
    view! {
        <h2>"Indicateurs collectifs d'activité des personnels"</h2>
        <p class="texte-attenue">"Désactivés tant que les personnels n'ont pas été informés. Aucun nom, aucun classement, aucune case de moins de trois personnes."</p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|i| view! { <Indicateur indicateur=i ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Indicateur(indicateur: ActiviteIndicateurDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let i = indicateur;
    let code = i.code.clone();
    let actif = i.actif;
    let manque = i
        .manque
        .iter()
        .map(|n| libelle_nature(n))
        .collect::<Vec<_>>()
        .join(", ");
    let attestations = i.attestations.clone();
    view! {
        <li>
            <strong>{i.libelle.clone()}</strong>" "
            <Badge libelle=if actif { "Activé" } else { "Désactivé" }/>
            <ul>
                {attestations.into_iter().map(|a| {
                    let id = a.id;
                    let texte = format!("{} le {}{}", libelle_nature(&a.nature), a.date_acte.format("%d/%m/%Y"),
                        a.instance_libelle.map(|s| format!(" ({s})")).unwrap_or_default());
                    view! {
                        <li>{texte}" "
                            {move || (!actif && moteur.get().a_etablissement("pilotage.parametrer")).then(|| view! {
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().pil_activite_retirer_attestation(id).await?;
                                        Ok("Attestation retirée.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || moteur.get().a_etablissement("pilotage.parametrer").then(|| view! {
                <Reglage code=code.clone() actif=actif manque=manque.clone() ecriture=ecriture/>
            })}
            {move || (actif && moteur.get().a_etablissement("pilotage.lire")).then(|| view! { <Valeurs code=i.code.clone()/> })}
        </li>
    }
}

#[component]
fn Reglage(code: String, actif: bool, manque: String, ecriture: Ecriture) -> impl IntoView {
    let code = StoredValue::new(code);
    let confirmer = RwSignal::new(false);
    let nature = RwSignal::new("information".to_string());
    let date = RwSignal::new(String::new());
    let instance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let basculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .pil_activite_activer(&code.get_value(), !actif)
                .await?;
            Ok(if actif {
                "Indicateur désactivé."
            } else {
                "Indicateur activé : les personnels sont informés."
            }
            .to_string())
        });
    });
    let attester = Callback::new(move |_| {
        let Ok(jour) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("Indiquez la date.".to_string()));
            return;
        };
        erreur.set(None);
        let b = AttesterActiviteBody {
            nature: nature.get_untracked(),
            date_acte: jour,
            instance: Some(instance.get_untracked()).filter(|s| !s.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client()
                .pil_activite_attester(&code.get_value(), &b)
                .await?;
            Ok("Attestation enregistrée.".to_string())
        });
    });
    let c = code.get_value();
    view! {
        <details>
            <summary>"Attester et activer"</summary>
            <Selection id=format!("pil-act-nature-{c}") libelle="Acte" valeur=nature
                options=["information", "consultation_cse", "consultation_instance"].iter()
                    .map(|n| (n.to_string(), libelle_nature(n).to_string())).collect()/>
            <ChampTexte id=format!("pil-act-date-{c}") libelle="Date" genre="date" valeur=date erreur=Signal::derive(move || erreur.get())/>
            {move || (nature.get() != "information").then(|| view! {
                <ChampTexte id=format!("pil-act-instance-{}", code.get_value()) libelle="Instance consultée" valeur=instance/>
            })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=attester>"Enregistrer l'attestation"</Bouton>
            {(!actif && !manque.is_empty()).then(|| view! { <p>{format!("Avant d'activer, il reste à attester : {manque}.")}</p> })}
            {if actif {
                view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=basculer>"Désactiver"</Bouton> }.into_any()
            } else {
                view! { <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Activer"</Bouton> }.into_any()
            }}
            <Confirmation ouvert=confirmer id=format!("pil-act-confirmer-{c}") titre="Activer cet indicateur ?"
                message="Tous les personnels recevront un avis avec la note d'information." libelle_confirmer="Activer et informer"
                on_confirmer=Callback::new(move |_| { confirmer.set(false); basculer.run(()); })/>
        </details>
    }
}

#[component]
fn Valeurs(code: String) -> impl IntoView {
    let valeurs = LocalResource::new(move || {
        let code = code.clone();
        async move { session::client().pil_activite_valeurs(&code).await }
    });
    view! {
        {move || match valeurs.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des valeurs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| valeurs.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune donnée depuis la rentrée."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="tableau">
                    <caption>"Depuis la rentrée, jusqu'à hier"</caption>
                    <thead><tr><th scope="col">"Discipline ou service"</th><th scope="col">"Valeur"</th><th scope="col">"Détail"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|l| view! {
                            <tr>
                                <th scope="row">{l.libelle}</th>
                                <td>{if l.masque { "Masqué (moins de trois personnes)".to_string() } else { l.valeur.unwrap_or_default() }}</td>
                                <td>{l.detail.unwrap_or_default()}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}
