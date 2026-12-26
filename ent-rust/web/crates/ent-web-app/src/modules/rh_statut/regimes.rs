//! `/web/rh/regimes` (RH23) : engagements à revoir, proposition, confirmation et changement de régime.

use ent_types::paie_rh::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Confirmation, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::*;
use super::{date_saisie, nom_de, noms_engagements, options_engagements, refuser, Page};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageRegimesRh() -> impl IntoView {
    view! {
        <Page titre="Régimes des engagements" sous_titre="Ce que ScolIA fait pour chaque engagement : paie, suivi, état au payeur ou rien." actions={&["rh.regime.lire", "rh.regime.confirmer"]}>
            <Contenu/>
        </Page>
    }
}

/// Choix du régime : vide, le serveur le déduit de la nature et de l'employeur.
#[derive(Clone, Copy)]
struct Choix {
    du: RwSignal<String>,
    regime: RwSignal<String>,
    payeur: RwSignal<String>,
    traitement: RwSignal<String>,
}

fn avec_vide(vide: &str, t: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once((String::new(), vide.to_string()))
        .chain(options(t))
        .collect()
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let confirme = Memo::new(move |_| moteur.get().a("rh.regime.confirmer"));
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let choisi = RwSignal::new(String::new());
    let choix = Choix {
        du: RwSignal::new(aujourdhui().to_string()),
        regime: RwSignal::new(String::new()),
        payeur: RwSignal::new(String::new()),
        traitement: RwSignal::new(String::new()),
    };
    let engagements = LocalResource::new(|| async { session::client().rhs_engagements().await });
    let a_revoir = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_regimes_a_revoir().await }
    });
    let historique = LocalResource::new(move || {
        let _ = version.get();
        let id = choisi.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => Some(session::client().rhs_regimes(id).await),
                None => None,
            }
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match engagements.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des engagements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| engagements.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let noms = StoredValue::new(noms_engagements(&l));
                view! {
                    <section class="rhe-section" aria-labelledby="reg-revoir">
                        <h2 id="reg-revoir" class="vs-section-titre">"À revoir"</h2>
                        {move || match a_revoir.get() {
                            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_revoir.refetch())/> }.into_any(),
                            Some(Ok(r)) if r.is_empty() => view! { <EtatVide titre="Rien à revoir" message="Chaque engagement en cours a un régime confirmé."/> }.into_any(),
                            Some(Ok(r)) => view! {
                                <ul class="rhe-liste">
                                    {r.into_iter().map(|a| {
                                        let id = a.engagement_id;
                                        let motif = if a.motif == "sans_regime" { "Sans régime" } else { "À confirmer" };
                                        view! {
                                            <li class="rhe-ligne">
                                                <strong>{noms.with_value(|n| nom_de(n, id))}</strong>
                                                <Badge libelle=motif ton=TonEtat::Avertissement/>
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(id.to_string()))>"Ouvrir"</Bouton>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            }.into_any(),
                        }}
                    </section>
                    <section class="rhe-section" aria-labelledby="reg-un">
                        <h2 id="reg-un" class="vs-section-titre">"Régime d'un engagement"</h2>
                        <Selection id="reg-engagement" libelle="Engagement" valeur=choisi options={options_engagements(&l)}/>
                        {move || match historique.get().flatten() {
                            None => ().into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/> }.into_any(),
                            Some(Ok(h)) => view! { <Historique h=h choisi=choisi choix=choix ecriture=ecriture confirme=confirme/> }.into_any(),
                        }}
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Historique(
    h: Vec<RegimeEngagementDto>,
    choisi: RwSignal<String>,
    choix: Choix,
    ecriture: Ecriture,
    confirme: Memo<bool>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let a_confirmer = RwSignal::new(None::<Uuid>);
    let courant = h
        .iter()
        .rev()
        .find(|r| r.au.is_none() && r.etat == "confirme")
        .map(|r| r.id);
    let vide = h.is_empty();
    let lignes = h
        .into_iter()
        .map(|r| {
            let id = r.id;
            let propose = r.etat == "propose";
            let (etat, ton) = if propose { ("Proposé", TonEtat::Avertissement) } else { ("Confirmé", TonEtat::Ok) };
            view! {
                <li class="rhe-ligne">
                    <strong>{periode(r.du, r.au)}</strong>
                    <span>{format!("{} · payé par : {} · {}", libelle(&REGIMES, &r.regime_juridique), libelle(&PAYEURS, &r.payeur_type), libelle(&TRAITEMENTS, &r.traitement))}</span>
                    <Badge libelle=etat ton=ton/>
                    {move || (propose && confirme.get()).then(|| view! {
                        <Bouton on_click=Callback::new(move |_| { a_confirmer.set(Some(id)); ouvert.set(true); })>"Confirmer ce régime"</Bouton>
                    })}
                </li>
            }
        })
        .collect_view();
    let envoyer = move || {
        let Some(du) = date_saisie(choix.du) else {
            return refuser(ecriture, "Indiquez la date d'effet.");
        };
        let (r, p, t) = (
            choix.regime.get_untracked(),
            choix.payeur.get_untracked(),
            choix.traitement.get_untracked(),
        );
        let complet = !r.is_empty() && !p.is_empty() && !t.is_empty();
        let aucun = r.is_empty() && p.is_empty() && t.is_empty();
        match courant {
            Some(id) => {
                if !complet {
                    return refuser(
                        ecriture,
                        "Un changement de régime demande le régime, le payeur et le traitement.",
                    );
                }
                ecriture.lancer(async move {
                    session::client()
                        .rhs_changer_regime(id, du, &r, &p, &t)
                        .await?;
                    Ok("Régime changé.".to_string())
                });
            }
            None => {
                let Ok(engagement) = choisi.get_untracked().parse::<Uuid>() else {
                    return;
                };
                if !complet && !aucun {
                    return refuser(
                        ecriture,
                        "Renseignez les trois choix, ou aucun pour la déduction.",
                    );
                }
                ecriture.lancer(async move {
                    let c = complet.then_some((r.as_str(), p.as_str(), t.as_str()));
                    session::client()
                        .rhs_proposer_regime(engagement, du, c)
                        .await?;
                    Ok("Régime proposé : à confirmer.".to_string())
                });
            }
        }
    };
    let titre = if courant.is_some() {
        "Changer de régime à une date"
    } else {
        "Proposer un régime"
    };
    let action = if courant.is_some() {
        "Changer le régime"
    } else {
        "Proposer"
    };
    view! {
        {vide.then(|| view! { <EtatVide titre="Aucun régime" message="Cet engagement n'a pas encore de régime."/> })}
        <ul class="rhe-liste">{lignes}</ul>
        {move || confirme.get().then(|| view! {
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <h3>{titre}</h3>
                <div class="rhe-grille">
                    <ChampTexte id="reg-du" libelle="À partir du" genre="date" valeur=choix.du/>
                    <Selection id="reg-regime" libelle="Régime juridique" valeur=choix.regime options={avec_vide("Déduire", &REGIMES)}/>
                    <Selection id="reg-payeur" libelle="Payeur" valeur=choix.payeur options={avec_vide("Déduire", &PAYEURS)}/>
                    <Selection id="reg-traitement" libelle="Traitement" valeur=choix.traitement options={avec_vide("Déduire", &TRAITEMENTS)}/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>{action}</Bouton>
            </form>
        })}
        <Confirmation
            ouvert=ouvert
            id="reg-confirmer"
            titre="Confirmer le régime"
            message="Un régime confirmé ne se réécrit plus : il se change à une date."
            on_confirmer=Callback::new(move |_| {
                if let Some(id) = a_confirmer.get_untracked() {
                    ecriture.lancer(async move {
                        session::client().rhs_confirmer_regime(id).await?;
                        Ok("Régime confirmé.".to_string())
                    });
                }
            })
        />
    }
}
