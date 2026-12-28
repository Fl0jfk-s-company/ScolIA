//! Reprise de l'ancien module de stages (socle 39, §26) : `/web/stages/reprise`. On colle l'export, on vérifie,
//! on désigne soi-même l'élève de chaque convention, puis on reprend. Rien n'est rapproché automatiquement.

use std::collections::HashMap;

use ent_types::stages_reprise::*;
use ent_web_ui::{Bouton, Case, EnTetePage, LienBouton, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;

fn lire(texte: &str) -> Result<ExportAncienStages, String> {
    if texte.trim().is_empty() {
        return Ok(ExportAncienStages::default());
    }
    serde_json::from_str(texte).map_err(|e| format!("Export illisible : {e}"))
}

#[component]
pub fn PageReprise() -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let analyse = RwSignal::new(None::<AnalyseRepriseDto>);
    let choix = RwSignal::new(HashMap::<String, RwSignal<String>>::new());
    let declares = RwSignal::new(false);
    let dispositif = RwSignal::new("pfmp".to_string());
    let bilan = RwSignal::new(None::<BilanRepriseDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let verifier = move |_| {
        let export = match lire(&texte.get_untracked()) {
            Ok(e) => e,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        ecriture.erreur.set(None);
        spawn_local(async move {
            match session::client().stages_analyser_reprise(&export).await {
                Ok(a) => {
                    choix.set(
                        a.conventions
                            .iter()
                            .map(|l| (l.source_id.clone(), RwSignal::new(String::new())))
                            .collect(),
                    );
                    bilan.set(None);
                    analyse.set(Some(a));
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    };
    let reprendre = move |_| {
        let Ok(export) = lire(&texte.get_untracked()) else {
            return;
        };
        let b = AppliquerRepriseBody {
            export,
            choix: choix.with_untracked(|c| {
                c.iter()
                    .filter_map(|(s, v)| {
                        Uuid::parse_str(&v.get_untracked())
                            .ok()
                            .map(|eleve_id| ChoixEleveBody {
                                source_id: s.clone(),
                                eleve_id,
                            })
                    })
                    .collect()
            }),
            dispositif_declares: declares.get_untracked().then(|| dispositif.get_untracked()),
        };
        ecriture.lancer(async move {
            let r = session::client().stages_appliquer_reprise(&b).await?;
            bilan.set(Some(r));
            analyse.set(None);
            Ok("Reprise faite.".to_string())
        });
    };
    let dispositifs = vec![
        (
            "pfmp".to_string(),
            "Formation en entreprise (lycée pro)".to_string(),
        ),
        (
            "observation_college".to_string(),
            "Observation (collège)".to_string(),
        ),
        ("seconde_gt".to_string(), "Seconde".to_string()),
        ("stage_sts".to_string(), "BTS".to_string()),
    ];
    view! {
        <Title text="Reprise des stages"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Reprendre l'ancien module".to_string()
            sous_titre="Offres et conventions de l'ancien outil, et stages déclarés dans la première version.".to_string()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <ZoneTexte id="stg-rep-export" libelle="Export de l'ancien outil (JSON : conventions, offers). Vide pour les seuls stages déclarés.".to_string() valeur=texte/>
        <Bouton on_click=Callback::new(verifier)>"Vérifier"</Bouton>
        {move || analyse.get().map(|a| {
            let n = a.declares_a_reprendre;
            view! {
                <p>{format!("{} offre(s), dont {} déjà reprise(s). {} convention(s).", a.offres, a.offres_deja_reprises, a.conventions.len())}</p>
                <ul class="stg-liste">
                    {a.conventions.into_iter().enumerate().map(|(i, l)| {
                        let valeur = choix.with_untracked(|c| c.get(&l.source_id).copied()).unwrap_or_else(|| RwSignal::new(String::new()));
                        let mut options = vec![(String::new(), "Ne pas reprendre".to_string())];
                        options.extend(l.candidats.iter().map(|c| (c.eleve_id.to_string(), c.libelle.clone())));
                        let possible = !l.deja_repris && l.probleme.is_none() && !l.candidats.is_empty();
                        let note = if l.deja_repris {
                            Some("Déjà reprise".to_string())
                        } else if let Some(p) = l.probleme {
                            Some(p)
                        } else {
                            l.candidats.is_empty().then(|| "Aucun élève ne correspond".to_string())
                        };
                        view! {
                            <li class="stg-carte">
                                <p><strong>{l.eleve}</strong>" · "{l.organisme}</p>
                                {note.map(|n| view! { <p class="texte-attenue">{n}</p> })}
                                {possible.then(|| view! {
                                    <Selection id=format!("stg-rep-{i}") libelle="Élève de l'ENT".to_string() valeur=valeur options=options/>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {(n > 0).then(|| view! {
                    <Case id="stg-rep-declares" libelle=format!("Reprendre aussi les {n} stage(s) déclaré(s) de la première version") coche=declares/>
                    <Selection id="stg-rep-disp" libelle="Type de ces stages".to_string() valeur=dispositif options=dispositifs.clone()/>
                })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(reprendre)>"Reprendre"</Bouton>
            }
        })}
        {move || bilan.get().map(|b| view! {
            <div class="stg-carte" role="status">
                <p>{format!("{} dossier(s), {} organisme(s) et {} offre(s) repris.", b.dossiers, b.organismes, b.offres)}</p>
                {(b.signees_a_enregistrer > 0).then(|| view! {
                    <p>{format!("{} convention(s) déjà signée(s) et encore à venir : enregistrez la signature depuis chaque dossier.", b.signees_a_enregistrer)}</p>
                })}
                <ul>{b.ecartes.into_iter().map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
            </div>
        })}
    }
}
