//! Barème de la campagne et relances sur dossiers incomplets (lot B2b, droit `bourses.gerer` jugé par le serveur).
//! Le barème guide l'accord (montant proposé) sans jamais le recalculer après coup. La relance ne nomme ni la pièce ni
//! l'élève dans le message envoyé aux familles ; l'écran ne montre que des comptes.

use ent_web_api::LigneBaremeBourse;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    centimes_borne, centimes_depuis, echelon_max, euros, libelle_cycle, options, options_echelons,
    CYCLES,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const PLAFOND_RESSOURCES_MAX: i64 = 100_000_000;

/// Lignes du barème et formulaire de pose d'une ligne. `close` : le barème d'une campagne close ne change plus.
#[component]
pub fn BaremeCampagne(
    campagne: Uuid,
    close: bool,
    lignes: Vec<LigneBaremeBourse>,
    ecriture: Ecriture,
) -> impl IntoView {
    let cycle = RwSignal::new("lycee".to_string());
    let echelon = RwSignal::new("1".to_string());
    let montant = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (c, Ok(e)) = (
            cycle.get_untracked(),
            echelon.get_untracked().parse::<i16>(),
        ) else {
            ecriture.manque("Choisissez le cycle et l'échelon.");
            return;
        };
        if e > echelon_max(&c) {
            erreur.set(Some("Le collège compte trois échelons.".to_string()));
            return;
        }
        let m = match centimes_depuis(&montant.get_untracked()) {
            Ok(m) => m,
            Err(msg) => {
                erreur.set(Some(msg));
                return;
            }
        };
        let p = plafond.get_untracked();
        let p = if p.trim().is_empty() {
            None
        } else {
            match centimes_borne(&p, PLAFOND_RESSOURCES_MAX) {
                Ok(v) => Some(v),
                Err(_) => {
                    erreur.set(Some(
                        "Plafond de ressources en euros, par exemple 24000.".to_string(),
                    ));
                    return;
                }
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .bourses_poser_bareme(campagne, &c, e, m, p)
                .await?;
            Ok("Ligne du barème enregistrée.".to_string())
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="brs-bareme">
            <h2 id="brs-bareme" class="vs-section-titre">"Barème de la campagne"</h2>
            <p>"Montant annuel par échelon. Il propose le montant à l'accord ; un accord garde son montant même si le barème change."</p>
            {if lignes.is_empty() {
                view! { <EtatVide titre="Barème non posé" message="Sans barème, le montant de l'accord se saisit librement."/> }.into_any()
            } else {
                view! {
                    <ul class="pile">
                        {lignes.iter().map(|l| {
                            let plafond = l.plafond_ressources_centimes
                                .map(|p| format!(" · plafond de ressources indicatif {}", euros(p)))
                                .unwrap_or_default();
                            view! { <li>{libelle_cycle(&l.cycle)}" · échelon "{l.echelon}" : "<strong>{euros(l.montant_annuel_centimes)}</strong>{plafond}</li> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {if close {
                view! { <Alerte niveau=Niveau::Info titre="Campagne close : le barème ne change plus."/> }.into_any()
            } else {
                view! {
                    <details>
                        <summary>"Poser ou modifier une ligne"</summary>
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <Selection id="brs-bar-cycle" libelle="Cycle" valeur=cycle options=options(&CYCLES)/>
                            <Selection id="brs-bar-ech" libelle="Échelon (collège 1 à 3, lycée 1 à 6)" valeur=echelon options=options_echelons("")/>
                            <ChampTexte id="brs-bar-montant" libelle="Montant annuel (€)" valeur=montant inputmode="decimal" requis=true/>
                            <ChampTexte id="brs-bar-plafond" libelle="Plafond de ressources du foyer (€, facultatif)" valeur=plafond inputmode="decimal" aide="Repère pour l'instruction : l'ENT ne garde jamais les ressources d'une famille."/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions">
                                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la ligne"</Bouton>
                            </div>
                        </form>
                    </details>
                }.into_any()
            }}
        </section>
    }
}

/// Dossiers en cours auxquels manque une pièce requise, et relance des familles (une fois par semaine et par dossier).
#[component]
pub fn Relances(campagne: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().bourses_incomplets(campagne).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="brs-relances">
            <h2 id="brs-relances" class="vs-section-titre">"Dossiers incomplets"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun dossier incomplet" message="Tous les dossiers en cours portent leurs pièces requises."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let total = l.len();
                    let recents = l.iter().filter(|d| d.relance_recente).count();
                    let a_relancer = total - recents;
                    let pieces: Vec<String> = {
                        let mut v: Vec<String> = l.iter().flat_map(|d| d.pieces_manquantes_libelles.clone()).collect();
                        v.sort();
                        v.dedup();
                        v
                    };
                    view! {
                        <p>
                            <strong>{total}</strong>" dossier(s) en cours sans "{pieces.join(", ").to_lowercase()}". "
                            {recents}" déjà relancé(s) depuis moins d'une semaine."
                        </p>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || a_relancer == 0) en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    let b = session::client().bourses_relancer(campagne).await?;
                                    Ok(format!("{} dossier(s) relancé(s) ; {} sans responsable joignable.", b.relances, b.sans_destinataire))
                                });
                            })>"Relancer les familles"</Bouton>
                        </div>
                        <p>"Le message ne dit ni quelle pièce manque ni pourquoi : il invite à ouvrir « Bourses » ou à contacter le secrétariat."</p>
                    }.into_any()
                }
            }}
        </section>
    }
}
