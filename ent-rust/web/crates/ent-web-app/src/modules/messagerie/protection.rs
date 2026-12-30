//! Protection et conservation (`/web/messages/protection`, direction) : indicateur de vigilance sans contenu,
//! référents (la direction les désigne ; un référent non directeur ne voit que les signaux), élimination des échanges anciens après visa, reprise des conversations d'un personnel qui part.
//! Le serveur refuse tout compte non habilité.

use std::collections::HashMap;

use super::complements::{DroitsDAcces, ReglageCharte};
use ent_web_api::{ApiError, CollegueAnnuaire, FilARedistribuer, LotElimination};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{libelle_signal, phrase_depart};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn options_personnes(annuaire: &[CollegueAnnuaire]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "Choisir une personne".to_string())];
    o.extend(
        annuaire
            .iter()
            .map(|c| (c.user_id.to_string(), c.nom.clone())),
    );
    o
}

#[component]
pub fn PageProtection() -> impl IntoView {
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    view! {
        <Title text="Protection et conservation de la messagerie"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Protection et conservation".to_string()
            sous_titre="Réservé à la direction et aux référents de vigilance.".to_string()
        />
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(a)) => view! {
                <Vigilance annuaire=a.clone()/>
                <ReserveDirection annuaire=a/>
            }.into_any(),
        }}
    }
}

#[component]
fn ReserveDirection(annuaire: Vec<CollegueAnnuaire>) -> impl IntoView {
    let droits = use_droits();
    view! {
        {move || droits.get().direction.then(|| view! {
            <Depart annuaire=annuaire.clone()/>
            <Suppleance annuaire=annuaire.clone()/>
            <Elimination/>
            <DroitsDAcces/>
            <ReglageCharte/>
        })}
    }
}

/// §11.2 : pendant une absence enregistrée, le suppléant rejoint les conversations avec les familles et les élèves.
#[component]
fn Suppleance(annuaire: Vec<CollegueAnnuaire>) -> impl IntoView {
    let absent = RwSignal::new(String::new());
    let suppleant = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let agir = move |terminer: bool| {
        let (Ok(a), Ok(s)) = (
            Uuid::parse_str(&absent.get_untracked()),
            Uuid::parse_str(&suppleant.get_untracked()),
        ) else {
            ecriture.erreur.set(Some(
                "Choisissez la personne absente et son suppléant.".into(),
            ));
            return;
        };
        ecriture.lancer(async move {
            let n = session::client()
                .suppleance_messagerie(a, s, terminer)
                .await?;
            Ok(if terminer {
                format!("{n} conversation(s) retirée(s) au suppléant.")
            } else {
                format!("{n} conversation(s) partagée(s) avec le suppléant.")
            })
        });
    };
    let options = options_personnes(&annuaire);
    let options_suppleant = options.clone();
    view! {
        <section aria-labelledby="suppleance-titre">
            <h2 id="suppleance-titre">"Suppléance pendant une absence"</h2>
            <p>"Le suppléant rejoint les conversations de la personne absente avec les familles et les élèves ; la personne absente les garde. Rien n'est envoyé aux familles, et le partage cesse de lui-même au retour de la personne absente."</p>
            <Selection id="suppleance-absent" libelle="La personne absente" valeur=absent options=options desactive=occupe/>
            <Selection id="suppleance-suppleant" libelle="Son suppléant" valeur=suppleant options=options_suppleant desactive=occupe/>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="msg-suivi-actions">
                <Bouton en_cours=occupe on_click=Callback::new(move |_| agir(false))>"Partager les conversations"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| agir(true))>"Terminer la suppléance"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Vigilance(annuaire: Vec<CollegueAnnuaire>) -> impl IntoView {
    let noms: HashMap<Uuid, String> = annuaire
        .iter()
        .map(|c| (c.user_id, c.nom.clone()))
        .collect();
    let signaux = LocalResource::new(|| async {
        let c = session::client();
        let l = c.vigilance_messagerie().await?;
        let ids: Vec<Uuid> = l.iter().map(|s| s.eleve_id).collect();
        let eleves = if ids.is_empty() {
            Vec::new()
        } else {
            c.messagerie_libelles_eleves(&ids).await.unwrap_or_default()
        };
        Ok::<_, ent_web_api::ApiError>((l, eleves))
    });
    let referent = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| signaux.refetch()));
    let designer = move |retirer: bool| {
        let Ok(id) = Uuid::parse_str(&referent.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez une personne.".into()));
            return;
        };
        ecriture.lancer(async move {
            if retirer {
                session::client().retirer_referent_vigilance(id).await?;
                Ok("Référent retiré.".to_string())
            } else {
                session::client().designer_referent_vigilance(id).await?;
                Ok("Référent désigné.".to_string())
            }
        });
    };
    let droits = use_droits();
    let options = options_personnes(&annuaire);
    view! {
        <section aria-labelledby="vigilance-titre">
            <h2 id="vigilance-titre">"Vigilance"</h2>
            <p>"Des faits comptés sur les échanges entre un adulte et un élève. Le contenu des messages n'est jamais lu."</p>
            {move || match signaux.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des signaux…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <p>"Les signaux ne sont lus que par les référents désignés."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| signaux.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucun signal"/> }.into_any(),
                Some(Ok((l, eleves))) => {
                    let noms = noms.clone();
                    view! {
                        <ul class="msg-suivi-liste">
                            {l.into_iter().map(|s| {
                                let adulte = noms.get(&s.adulte_user_id).cloned().unwrap_or_else(|| "Un adulte".into());
                                let eleve = eleves.iter().find(|e| e.id == s.eleve_id).map(|e| e.label.clone()).unwrap_or_else(|| "un élève".into());
                                let detail = s.signaux.iter().map(|c| libelle_signal(c)).collect::<Vec<_>>().join(", ");
                                let fils = s.fil_ids.iter().enumerate().map(|(i, f)| view! {
                                    <li><a href=super::supervision::adresse_supervision(*f)>{format!("Consulter la conversation {} (motivé)", i + 1)}</a></li>
                                }).collect_view();
                                view! { <li class="carte"><p><strong>{format!("{adulte} et {eleve}")}</strong></p><p>{detail}</p><ul>{fils}</ul></li> }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <Show when=move || droits.get().direction>
                <Selection id="vigilance-referent" libelle="Référent de vigilance" valeur=referent options=options.clone()/>
                {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="msg-suivi-actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| designer(false))>"Désigner"</Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| designer(true))>"Retirer"</Bouton>
                </div>
            </Show>
        </section>
    }
}

#[component]
fn Depart(annuaire: Vec<CollegueAnnuaire>) -> impl IntoView {
    let partant = RwSignal::new(String::new());
    let successeur = RwSignal::new(String::new());
    let fils: RwSignal<Option<(Uuid, Vec<FilARedistribuer>)>> = RwSignal::new(None);
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let voir = move || {
        fils.set(None);
        let Ok(p) = Uuid::parse_str(&partant.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez la personne qui part.".into()));
            return;
        };
        ecriture.lancer(async move {
            let l = session::client().fils_du_depart(p).await?;
            let n = l.len();
            fils.set(Some((p, l)));
            Ok(format!("{n} conversation(s) à reprendre ou clore."))
        });
    };
    let transferer = Callback::new(move |_: ()| {
        let (Some((p, _)), Ok(s)) = (
            fils.get_untracked(),
            Uuid::parse_str(&successeur.get_untracked()),
        ) else {
            ecriture.erreur.set(Some("Choisissez qui reprend.".into()));
            return;
        };
        ecriture.lancer(async move {
            let b = session::client().redistribuer_depart(p, s).await?;
            fils.set(None);
            Ok(format!(
                "{} conversation(s) reprise(s), {} close(s).",
                b.redistribues, b.clos
            ))
        });
    });
    let options = options_personnes(&annuaire);
    let options_successeur = options.clone();
    view! {
        <section aria-labelledby="depart-titre">
            <h2 id="depart-titre">"Départ d'un personnel"</h2>
            <Selection id="depart-partant" libelle="La personne qui part" valeur=partant options=options desactive=occupe/>
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| voir())>"Voir ses conversations"</Bouton>
            </div>
            {move || fils.get().map(|(_, l)| view! { <p>{phrase_depart(&l)}</p> })}
            <Selection id="depart-successeur" libelle="Qui les reprend" valeur=successeur options=options_successeur desactive=occupe/>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Show when=move || fils.with(|f| f.as_ref().is_some_and(|(_, l)| !l.is_empty()))>
                <div class="msg-suivi-actions">
                    <Bouton en_cours=occupe on_click=Callback::new(move |_| confirmer.set(true))>"Transférer"</Bouton>
                </div>
            </Show>
            <Confirmation
                ouvert=confirmer
                id="depart-confirmer"
                titre="Transférer ces conversations ?"
                message="Les conversations avec les familles et les élèves passent à la personne choisie ; les échanges internes sont clos."
                libelle_confirmer="Transférer"
                on_confirmer=transferer
            />
        </section>
    }
}

#[component]
fn Elimination() -> impl IntoView {
    let lot: RwSignal<Option<LotElimination>> = RwSignal::new(None);
    let visa = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let proposer = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            let l = session::client().proposer_elimination().await?;
            let n = l.nb_fils;
            lot.set(Some(l));
            Ok(format!(
                "{n} conversation(s) arrivées au terme de leur conservation."
            ))
        });
    });
    let viser = Callback::new(move |_: ()| {
        let Some(id) = lot.get_untracked().and_then(|l| l.lot_id) else {
            return;
        };
        let v = visa.get_untracked().trim().to_string();
        if v.is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez la référence du visa.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client().viser_elimination(id, &v).await?;
            let b = session::client().executer_elimination(id).await?;
            lot.set(None);
            Ok(format!(
                "{} conversation(s) détruite(s), {} conservée(s), {} fichier(s) à reprendre.",
                b.detruits, b.preserves, b.echecs_pieces
            ))
        });
    });
    view! {
        <section aria-labelledby="elimination-titre">
            <h2 id="elimination-titre">"Élimination des échanges anciens"</h2>
            <p>"Les conversations gelées ne sont jamais concernées."</p>
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=proposer>"Préparer la liste"</Bouton>
            </div>
            {move || lot.get().filter(|l| l.lot_id.is_some()).map(|l| view! {
                <p>{format!("{} conversation(s) dans la liste.", l.nb_fils)}</p>
                <ChampTexte id="elimination-visa" libelle="Référence du visa (archives ou direction)" valeur=visa desactive=occupe/>
                <div class="msg-suivi-actions">
                    <Bouton variante=Variante::Danger en_cours=occupe on_click=Callback::new(move |_| confirmer.set(true))>"Éliminer"</Bouton>
                </div>
            })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Confirmation
                ouvert=confirmer
                id="elimination-confirmer"
                titre="Éliminer définitivement ?"
                message="Les messages de ces conversations seront détruits. Cette action ne s'annule pas."
                libelle_confirmer="Éliminer"
                danger=true
                on_confirmer=viser
            />
        </section>
    }
}
