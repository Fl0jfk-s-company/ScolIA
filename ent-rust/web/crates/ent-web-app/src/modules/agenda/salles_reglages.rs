//! Réglages des salles : règle de chaque salle (réservable, sur validation, horizon…) et réglages
//! d'établissement. Le serveur revérifie les droits.

use ent_types::agenda::{ContexteLieux, LieuResume, RegleLieu};
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::composer_regle;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;

#[component]
pub fn ReglagesSalles(
    ecriture: Ecriture,
    lieux: Vec<LieuResume>,
    contexte: ContexteLieux,
) -> impl IntoView {
    let s = || RwSignal::new(String::new());
    let (salle, mode, valideur) = (s(), s(), s());
    let (delai, duree, horizon) = (s(), s(), s());
    let erreur = RwSignal::new(None::<String>);
    let charger = move || {
        let Ok(id) = Uuid::parse_str(&salle.get_untracked()) else {
            ecriture.manque("Choisissez une salle.");
            return;
        };
        spawn_local(async move {
            match session::client().agenda_regle_lieu(id).await {
                Ok(r) => {
                    let _ = mode.try_set(r.mode);
                    let _ = valideur.try_set(
                        r.valideur_user_id
                            .map(|u| u.to_string())
                            .unwrap_or_default(),
                    );
                    let _ = delai.try_set(r.delai_min_heures.to_string());
                    let _ = duree.try_set(r.duree_max_minutes.to_string());
                    let _ = horizon.try_set(r.horizon_jours.to_string());
                }
                Err(e) => {
                    let _ = erreur.try_set(Some(message_echec(e)));
                }
            }
        });
    };
    Effect::new(move |_| {
        salle.track();
        charger();
    });
    let salles: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une salle".to_string()))
            .chain(
                lieux
                    .iter()
                    .map(|l| (l.salle_id.to_string(), l.libelle.clone())),
            )
            .collect();
    let valideurs: Vec<(String, String)> = std::iter::once((String::new(), "Aucun".to_string()))
        .chain(
            contexte
                .collegues
                .iter()
                .map(|p| (p.user_id.to_string(), p.nom.clone())),
        )
        .collect();
    let reglage = move |cle: &'static str, libelle: &'static str, valeur: bool| {
        view! {
            <label class="ui-case">
                <input
                    type="checkbox"
                    checked=valeur
                    on:change=move |ev| {
                        let v = event_target_checked(&ev);
                        ecriture.lancer(async move {
                            session::client().agenda_reglage_salles(cle, v).await?;
                            Ok("Réglage enregistré.".to_string())
                        });
                    }
                />
                {libelle}
            </label>
        }
    };
    let heure_debut = RwSignal::new(contexte.heure_debut_journee.clone());
    view! {
        <details class="sal-reglages">
            <summary>"Réglages des salles"</summary>
            <form
                on:submit=move |ev| {
                    ev.prevent_default();
                    let Ok(id) = Uuid::parse_str(&salle.get_untracked()) else {
                        erreur.set(Some("Choisissez la salle.".into()));
                        return;
                    };
                    let regle: Result<RegleLieu, String> = composer_regle(
                        &mode.get_untracked(),
                        &valideur.get_untracked(),
                        &delai.get_untracked(),
                        &duree.get_untracked(),
                        &horizon.get_untracked(),
                    );
                    match regle {
                        Err(m) => erreur.set(Some(m)),
                        Ok(r) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().agenda_parametrer_lieu(id, &r).await?;
                                Ok("Règle de la salle enregistrée.".to_string())
                            });
                        }
                    }
                }
            >
                <div class="sal-champs">
                    <Selection id="sal-regle-salle" libelle="Salle à régler" valeur=salle options=salles/>
                    <Selection
                        id="sal-regle-mode"
                        libelle="Réservation"
                        valeur=mode
                        options=vec![
                            ("toujours".to_string(), "Libre".to_string()),
                            ("sur_validation".to_string(), "Sur validation".to_string()),
                            ("jamais".to_string(), "Non réservable".to_string()),
                        ]
                    />
                    <Selection id="sal-regle-valideur" libelle="Valideur" valeur=valideur options=valideurs/>
                    <ChampTexte id="sal-regle-delai" libelle="Délai minimal (heures)" genre="number" valeur=delai/>
                    <ChampTexte id="sal-regle-duree" libelle="Durée maximale (minutes)" genre="number" valeur=duree/>
                    <ChampTexte id="sal-regle-horizon" libelle="Horizon (jours ; les gestionnaires ne sont pas limités)" genre="number" valeur=horizon/>
                </div>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la règle"</Bouton>
            </form>
            <fieldset class="sal-etablissement">
                <legend>"Pour tout l'établissement"</legend>
                {reglage("salles.reserver_pour_collegue_ouvert", "Tout le personnel peut réserver pour un collègue", contexte.reserver_pour_collegue_ouvert)}
                {reglage("salles.confirmation_demandeur", "Envoyer une confirmation à la personne qui réserve", contexte.confirmation_demandeur)}
                {reglage("salles.planning_montre_professeur", "Nommer le professeur des cours dans le planning", contexte.planning_montre_professeur)}
                <ChampTexte id="sal-debut-journee" libelle="Début du planning (sans grille horaire)" genre="time" valeur=heure_debut/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        let h = heure_debut.get_untracked();
                        ecriture.lancer(async move {
                            session::client().agenda_reglage_salles("salles.heure_debut_journee", h).await?;
                            Ok("Réglage enregistré.".to_string())
                        });
                    })>
                    "Enregistrer l'heure"
                </Bouton>
            </fieldset>
        </details>
    }
}
