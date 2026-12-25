//! Volet santé d'une sortie : récapitulatif (trousses à emporter, alertes de PAI, numéros du pays), trousse emportée ou
//! rendue, décision de participation sous PAI, premiers secours. L'écran n'ajoute aucune règle : qui voit le volet
//! (porteur, encadrants, cercle de soins), qui décide (infirmerie, direction) et les états de la sortie sont ceux du
//! serveur. Jamais le diagnostic. Un accès refusé masque la section sans bruit.

use ent_types::sante::RecapSanteSortieDto;
use ent_types::voyages::{ParticipantDto, SortieDetailDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, Case, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_jour_j::{nom_complet, partis};
use super::modele_sante_sortie::{
    composer_decision_pai, composer_secours, phrase_alerte, phrase_secours, phrase_trousse,
    DECISIONS_PAI, MESURES,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SanteSortie(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let etat = d.sortie.etat.clone();
    let decide = d.acces.valider;
    let visible = matches!(etat.as_str(), "prete" | "en_cours" | "rentree")
        && (d.acces.porteur || d.acces.encadrant || d.acces.valider);
    visible.then(move || {
        let recap = LocalResource::new(move || async move { session::client().sante_sortie_recap(id).await });
        let participants = LocalResource::new(move || async move { session::client().voyage_participants(id).await });
        view! {
            <section aria-labelledby="voy-sante">
                <h2 id="voy-sante" class="vs-section-titre">"Santé de la sortie"</h2>
                {move || match recap.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement du volet santé…"/> }.into_any(),
                    // Pas de volet santé pour ce profil : la section ne dit rien.
                    Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| recap.refetch())/> }.into_any(),
                    Some(Ok(r)) => {
                        let liste = participants.get().and_then(|p| p.ok()).unwrap_or_default();
                        view! { <SanteContenu id=id etat=etat.clone() r=r liste=liste decide=decide ecriture=ecriture/> }.into_any()
                    }
                }}
            </section>
        }
    })
}

#[component]
fn SanteContenu(
    id: Uuid,
    etat: String,
    r: RecapSanteSortieDto,
    liste: Vec<ParticipantDto>,
    decide: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let clos = r.volet_clos;
    let mouvement = matches!(etat.as_str(), "prete" | "en_cours") && !clos;
    let pays = r.numeros_pays.clone();
    let decision = RwSignal::new("participe".to_string());
    let options_decision: Vec<(String, String)> = DECISIONS_PAI
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        {clos.then(|| view! { <Alerte niveau=Niveau::Info titre="Le volet santé de cette sortie est clos."/> })}
        {pays.map(|p| view! {
            <p><strong>{format!("Numéros d'urgence — {} : {}", p.pays, p.general)}</strong>
               {(!p.services.is_empty()).then(|| format!(" ({})", p.services.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(", ")))}
               " · à vérifier avant le départ."</p>
        })}
        <h3>"Alertes"</h3>
        {if r.alertes.is_empty() {
            view! { <p class="texte-attenue">"Rien à signaler."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {r.alertes.iter().map(|a| {
                        let (eleve, ph) = (a.eleve_id, phrase_alerte(a));
                        view! {
                            <li class="voy-ligne">
                                <span>{ph}</span>
                                {decide.then(|| view! {
                                    <Selection id=format!("voy-pai-{eleve}") libelle="Décision" valeur=decision options=options_decision.clone()/>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        match composer_decision_pai(eleve, &decision.get_untracked()) {
                                            Err(m) => ecriture.erreur.set(Some(m)),
                                            Ok(s) => ecriture.lancer(async move {
                                                session::client().sante_sortie_pai_decision(id, &s).await?;
                                                Ok("Décision enregistrée.".to_string())
                                            }),
                                        }
                                    })>"Décider"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3>"Trousses"</h3>
        {if r.trousses.is_empty() {
            view! { <p class="texte-attenue">"Aucune trousse à emporter."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {r.trousses.iter().map(|t| {
                        let (tr, ph, emportee, rendue) = (t.trousse_id, phrase_trousse(t), t.emportee, t.rendue);
                        view! {
                            <li class="voy-ligne">
                                <span>{ph}</span>
                                {(mouvement && !emportee).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().sante_sortie_trousse_emportee(id, tr).await?;
                                            Ok("Trousse emportée.".to_string())
                                        })
                                    })>"Emportée"</Bouton>
                                })}
                                {(emportee && !rendue).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().sante_sortie_trousse_retour(id, tr, "presente").await?;
                                            Ok("Trousse rendue.".to_string())
                                        })
                                    })>"Rendue"</Bouton>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().sante_sortie_trousse_retour(id, tr, "manquante").await?;
                                            Ok("Trousse signalée manquante.".to_string())
                                        })
                                    })>"Manquante"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(etat == "en_cours" && !clos).then(|| view! { <Secours id=id liste=liste.clone() ecriture=ecriture/> })}
        {(!r.premiers_secours.is_empty()).then(|| view! {
            <h3>"Premiers secours"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.premiers_secours.iter().map(|s| view! { <li class="voy-ligne">{phrase_secours(s)}</li> }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn Secours(id: Uuid, liste: Vec<ParticipantDto>, ecriture: Ecriture) -> impl IntoView {
    let eleves: Vec<(String, String)> = partis(&liste)
        .into_iter()
        .map(|p| (p.eleve_id.to_string(), nom_complet(p)))
        .collect();
    if eleves.is_empty() {
        return ().into_any();
    }
    let eleve = RwSignal::new(eleves[0].0.clone());
    let famille = RwSignal::new(false);
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = MESURES
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let envoi = cases.clone();
    view! {
        <h3>"Saisir un premier secours"</h3>
        <Selection id="voy-secours-eleve" libelle="Élève" valeur=eleve options=eleves/>
        <fieldset>
            <legend>"Mesures prises"</legend>
            {cases.iter().enumerate().map(|(i, (_, l, c))| view! {
                <Case id=format!("voy-secours-m{i}") libelle=*l coche=*c/>
            }).collect_view()}
        </fieldset>
        <Case id="voy-secours-famille" libelle="La famille a été prévenue" coche=famille/>
        <div class="voy-actions">
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let mesures: Vec<String> =
                    envoi.iter().filter(|(_, _, c)| c.get_untracked()).map(|(code, _, _)| (*code).to_string()).collect();
                let e = Uuid::parse_str(&eleve.get_untracked()).ok();
                match composer_secours(e, &mesures, famille.get_untracked(), None) {
                    Err(m) => ecriture.erreur.set(Some(m)),
                    Ok(s) => ecriture.lancer(async move {
                        session::client().sante_sortie_secours(id, &s).await?;
                        Ok("Premier secours enregistré, l'infirmerie le lit.".to_string())
                    }),
                }
            })>"Enregistrer le premier secours"</Bouton>
        </div>
    }
    .into_any()
}
