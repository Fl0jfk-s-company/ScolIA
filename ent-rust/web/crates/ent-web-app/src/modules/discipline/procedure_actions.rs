//! Procédure disciplinaire (socle 13, lot D3b) : actions du dossier — émettre une pièce, consigner la défense,
//! prononcer ou lever une mesure conservatoire, décider.
//!
//! Aucune règle métier ici : le serveur contrôle les droits, les délais (décision impossible avant la fin du délai de
//! défense, information préalable notifiée), la cohérence de la sanction (durée, sursis, services, plafonds), la saisine
//! imposée du conseil et la motivation ; l'écran lit les valeurs, les envoie et montre le refus motivé tel quel.

use ent_types::discipline_d3::MesureConservatoireDto;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Dialogue, Niveau, Selection, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_d3::{
    corps_decision, corps_defense, corps_levee, corps_mesure, corps_piece, options, SaisieDecision,
    CATEGORIES_SANCTION, FONDEMENTS_MESURE, MODES_REMISE, NATURES_DEFENSE, NATURES_PIECE,
    PORTEES_MESURE, SERVICES_ANNEXES, SURSIS,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Options d'une liste fermée, précédées d'un « Choisir… » vide.
fn a_choisir(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(options(liste))
        .collect()
}

#[component]
pub fn ActionsProcedure(
    id: Uuid,
    mesures: Vec<MesureConservatoireDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <section aria-labelledby="proc-actions">
            <h2 id="proc-actions" class="dis-titre-section">"Agir sur le dossier"</h2>
            <div class="dis-actions">
                <DialoguePiece id=id ecriture=ecriture/>
                <DialogueDefense id=id ecriture=ecriture/>
                <DialogueMesure id=id ecriture=ecriture/>
                <DialogueDecision id=id ecriture=ecriture/>
            </div>
            <ul class="dis-personnes">
                {mesures.into_iter().map(|m| view! { <LigneMesure m=m ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
    }
}

// ─── Émettre une pièce ───

#[component]
fn DialoguePiece(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let nature = RwSignal::new(String::new());
    let mode = RwSignal::new(String::new());
    let confirmer = move |_| match corps_piece(&nature.get(), &mode.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_emettre_piece(id, &corps)
                    .await
                    .map(|p| format!("Pièce émise : {} exemplaire(s).", p.exemplaires.len()))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Émettre une pièce"</Bouton>
        <Dialogue ouvert=ouvert titre="Émettre une pièce".to_string() id=format!("proc-piece-{id}")>
            <p>"Un exemplaire est émis pour chaque destinataire ; la preuve de remise se suit ensuite pièce par pièce."</p>
            <Selection id=format!("proc-piece-nature-{id}") libelle="Pièce".to_string() valeur=nature options=a_choisir(NATURES_PIECE) requis=true/>
            <Selection id=format!("proc-piece-mode-{id}") libelle="Mode de remise".to_string() valeur=mode options=a_choisir(MODES_REMISE) requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Émettre"</Bouton>
            </div>
        </Dialogue>
    }
}

// ─── Défense ───

#[component]
fn DialogueDefense(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let nature = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let presents = RwSignal::new(String::new());
    let copie = RwSignal::new(false);
    let confirmer =
        move |_| match corps_defense(&nature.get(), &texte.get(), &presents.get(), copie.get()) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .discipline_enregistrer_defense(id, &corps)
                        .await
                        .map(|_| "Défense consignée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Consigner la défense"</Bouton>
        <Dialogue ouvert=ouvert titre="Consigner la défense".to_string() id=format!("proc-defense-{id}")>
            <p>"Ce que l'élève ou sa famille dit ou écrit est consigné tel quel. Le choix de se taire n'est jamais interprété."</p>
            <Selection id=format!("proc-def-nature-{id}") libelle="Nature".to_string() valeur=nature options=a_choisir(NATURES_DEFENSE) requis=true/>
            <ZoneTexte id=format!("proc-def-texte-{id}") libelle="Compte rendu ou observations".to_string() valeur=texte/>
            <ChampTexte id=format!("proc-def-presents-{id}") libelle="Personnes présentes (facultatif)".to_string() valeur=presents/>
            <Case id=format!("proc-def-copie-{id}") libelle="Une copie du compte rendu a été remise".to_string() coche=copie/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Consigner"</Bouton>
            </div>
        </Dialogue>
    }
}

// ─── Mesure conservatoire ───

#[component]
fn DialogueMesure(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let fondement = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let mode = RwSignal::new(String::new());
    let portee = RwSignal::new("etablissement".to_string());
    let confirmer = move |_| match corps_mesure(
        &fondement.get(),
        &fin.get(),
        &motif.get(),
        &mode.get(),
        &portee.get(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_prononcer_mesure(id, &corps)
                    .await
                    .map(|_| "Mesure conservatoire prononcée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Mesure conservatoire"</Bouton>
        <Dialogue ouvert=ouvert titre="Mesure conservatoire".to_string() id=format!("proc-mesure-{id}")>
            <p>"Elle n'est pas une sanction. Le serveur refuse ce que le fondement ne permet pas."</p>
            <Selection id=format!("proc-mes-fond-{id}") libelle="Fondement".to_string() valeur=fondement options=a_choisir(FONDEMENTS_MESURE) requis=true/>
            <Selection id=format!("proc-mes-portee-{id}") libelle="Portée".to_string() valeur=portee options=options(PORTEES_MESURE)/>
            <ChampTexte id=format!("proc-mes-fin-{id}") libelle="Jusqu'au".to_string() valeur=fin genre="date" requis=true/>
            <ZoneTexte id=format!("proc-mes-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
            <Selection id=format!("proc-mes-mode-{id}") libelle="Mode de remise de la notification".to_string() valeur=mode options=a_choisir(MODES_REMISE) requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Prononcer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn LigneMesure(m: MesureConservatoireDto, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let mode = RwSignal::new(String::new());
    let levee = m.levee_le.is_some();
    let confirmer = move |_| match corps_levee(&motif.get(), &mode.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_lever_mesure(id, &corps)
                    .await
                    .map(|_| "Mesure levée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>"Mesure conservatoire"</strong>
                {format!(" du {} au {}", date_longue(m.debut), date_longue(m.fin))}
                {levee.then_some(" · levée")}
            </p>
            <p class="texte-attenue">{m.motif.clone()}</p>
            {(!levee).then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Lever la mesure"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Lever la mesure".to_string() id=format!("proc-levee-{id}")>
                <ZoneTexte id=format!("proc-levee-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
                <Selection id=format!("proc-levee-mode-{id}") libelle="Mode de remise de la levée".to_string() valeur=mode options=a_choisir(MODES_REMISE) requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Lever"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

// ─── Décision ───

#[component]
fn DialogueDecision(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let categorie = RwSignal::new(String::new());
    let service = RwSignal::new(String::new());
    let duree = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let sursis = RwSignal::new("aucun".to_string());
    let sursis_jours = RwSignal::new(String::new());
    let revocable = RwSignal::new(String::new());
    let alternative = RwSignal::new(false);
    let motivation = RwSignal::new(String::new());
    let confirmer = move |_| {
        let saisie = SaisieDecision {
            categorie: categorie.get(),
            service: service.get(),
            duree_jours: duree.get(),
            debut: debut.get(),
            heures: heures.get(),
            sursis: sursis.get(),
            sursis_jours: sursis_jours.get(),
            revocable_jusqu_au: revocable.get(),
            alternative_proposee: alternative.get(),
            motivation: motivation.get(),
        };
        match corps_decision(&saisie) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .discipline_decider(id, &corps)
                        .await
                        .map(|r| {
                            let a = r.alertes.len();
                            if a == 0 {
                                format!("Sanction {} prononcée.", r.sanction.numero)
                            } else {
                                format!(
                                    "Sanction {} prononcée ({a} alerte(s) à lire dans le dossier).",
                                    r.sanction.numero
                                )
                            }
                        })
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Décider"</Bouton>
        <Dialogue ouvert=ouvert titre="Décision du chef d'établissement".to_string() id=format!("proc-decision-{id}")>
            <Alerte niveau=Niveau::Info titre="Le serveur vérifie le délai de défense, la notification de l'information préalable, la cohérence de la sanction et la saisine imposée du conseil. Il motive tout refus.".to_string()/>
            <Selection id=format!("proc-dec-cat-{id}") libelle="Sanction".to_string() valeur=categorie options=a_choisir(CATEGORIES_SANCTION) requis=true/>
            <Selection id=format!("proc-dec-service-{id}") libelle="Service annexe (exclusion de service)".to_string() valeur=service options=options(SERVICES_ANNEXES)/>
            <ChampTexte id=format!("proc-dec-duree-{id}") libelle="Durée (jours)".to_string() valeur=duree genre="number" inputmode="numeric"/>
            <ChampTexte id=format!("proc-dec-debut-{id}") libelle="Début".to_string() valeur=debut genre="date"/>
            <ChampTexte id=format!("proc-dec-heures-{id}") libelle="Heures (responsabilisation)".to_string() valeur=heures genre="number" inputmode="numeric"/>
            <Selection id=format!("proc-dec-sursis-{id}") libelle="Sursis".to_string() valeur=sursis options=options(SURSIS)/>
            <ChampTexte id=format!("proc-dec-sursis-j-{id}") libelle="Jours avec sursis".to_string() valeur=sursis_jours genre="number" inputmode="numeric"/>
            <ChampTexte id=format!("proc-dec-revoc-{id}") libelle="Sursis révocable jusqu'au".to_string() valeur=revocable genre="date"/>
            <Case id=format!("proc-dec-alt-{id}") libelle="Une mesure alternative a été proposée".to_string() coche=alternative/>
            <ZoneTexte id=format!("proc-dec-motiv-{id}") libelle="Motivation (lue par l'élève et sa famille)".to_string() valeur=motivation requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Prononcer la sanction"</Bouton>
            </div>
        </Dialogue>
    }
}
