//! Compléments de la publication : date de diffusion aux familles, signalements des personnels (EDT-157),
//! version individuelle d'un élève (EDT-156).

use chrono::NaiveDateTime;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

const MOTIFS: [(&str, &str); 10] = [
    ("parcours_amenage", "Parcours aménagé"),
    ("upe2a", "UPE2A"),
    ("ulis", "ULIS"),
    ("decloisonnement", "Décloisonnement"),
    ("avance", "Cours d'un niveau supérieur"),
    ("scolarite_partagee", "Scolarité partagée"),
    ("echange", "Échange"),
    ("accueil_temporaire", "Accueil temporaire"),
    ("dispense_cours", "Dispense de cours"),
    ("autre", "Autre"),
];

#[component]
pub fn Diffusion(
    version: Uuid,
    ecriture: Ecriture,
    #[prop(into)] peut: Signal<bool>,
) -> impl IntoView {
    let quand = RwSignal::new(String::new());
    let changer = move |_| {
        let Ok(local) = NaiveDateTime::parse_from_str(&quand.get_untracked(), "%Y-%m-%dT%H:%M")
        else {
            ecriture
                .erreur
                .set(Some("Choisissez une date et une heure.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .edt_regler_diffusion(version, paris_vers_utc(local))
                .await?;
            Ok("Date de diffusion changée.".to_string())
        });
    };
    view! {
        {move || peut.get().then(|| view! {
            <ChampTexte id="epu-diffusion" libelle="Diffuser aux familles le (avant le premier jour d'effet)" valeur=quand genre="datetime-local"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(changer)>"Changer la date de diffusion"</Bouton>
        })}
    }
}

#[component]
pub fn Signalements(version: Uuid, #[prop(into)] peut: Signal<bool>) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().edt_signalements(version).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <h3>"Erreurs signalées par les personnels"</h3>
        {move || match liste.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|s| {
                        let reponse = RwSignal::new(String::new());
                        let id = s.id;
                        let attente = s.traite_le.is_none();
                        let champ = format!("epu-reponse-{id}");
                        let texte = format!("{} ({}) : {}", s.auteur, date_heure_paris(s.cree_le), s.texte);
                        view! {
                            <li class="ui-liste__element">
                                <span>{texte}</span>
                                {s.traite_le.map(|_| view! { <span class="texte-attenue">{s.reponse.clone().map_or("Traité".to_string(), |r| format!("Traité : {r}"))}</span> })}
                                {move || (attente && peut.get()).then(|| {
                                    let champ = champ.clone();
                                    view! {
                                        <ChampTexte id=champ libelle="Réponse (facultative)" valeur=reponse/>
                                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                            let r = Some(reponse.get_untracked()).filter(|r| !r.trim().is_empty());
                                            ecr.lancer(async move {
                                                session::client().edt_traiter_signalement(id, r).await?;
                                                Ok("Signalement traité.".to_string())
                                            });
                                        })>"Marquer traité"</Bouton>
                                    }
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            None => ().into_any(),
        }}
        <RetourEcriture ecriture=ecr/>
    }
}

/// EDT-156 : ajouter ou retirer un cours à un élève, daté, sans republier l'établissement.
#[component]
pub fn Individuelle(annee: Uuid) -> impl IntoView {
    let cours = LocalResource::new(move || async move {
        session::client()
            .cours_structure(Some(annee), false, false)
            .await
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let motif = RwSignal::new("parcours_amenage".to_string());
    let ajouter = RwSignal::new(String::new());
    let retirer = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let moteur = use_droits_moteur();
    let envoyer = move |_| {
        let Some((eleve_id, _)) = eleve.get_untracked() else {
            ecr.erreur.set(Some("Choisissez un élève.".into()));
            return;
        };
        let un = |s: RwSignal<String>| {
            Uuid::parse_str(&s.get_untracked())
                .ok()
                .into_iter()
                .collect::<Vec<_>>()
        };
        let (plus, moins) = (un(ajouter), un(retirer));
        if plus.is_empty() && moins.is_empty() {
            ecr.erreur
                .set(Some("Choisissez un cours à ajouter ou à retirer.".into()));
            return;
        }
        let jour = |s: RwSignal<String>| Some(s.get_untracked()).filter(|d| !d.is_empty());
        let commande = json!({
            "eleve_id": eleve_id,
            "motif_code": motif.get_untracked(),
            "a_partir_du": jour(du),
            "au": jour(au),
            "ajouter": plus,
            "retirer": moins,
        });
        ecr.lancer(async move {
            let r = session::client().edt_publier_individuelle(&commande).await?;
            Ok(if r.applique || r.deja_fait {
                "Emploi du temps de l'élève mis à jour ; l'élève et, s'il est mineur, ses responsables sont prévenus.".to_string()
            } else {
                format!("Rien n'est changé : {} conflit(s) d'horaire avec ses autres cours.", r.conflits.len())
            })
        });
    };
    view! {
        <Show when=move || moteur.get().peut_publier_edt()>
        <section class="epu-section" aria-labelledby="epu-individuelle">
            <h2 id="epu-individuelle" class="vs-section-titre">"Emploi du temps d'un seul élève"</h2>
            <RechercheEleve id="epu-ind-eleve" libelle="Élève" on_choisir=Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)))/>
            {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève choisi : {nom}")}</p> })}
            <Selection id="epu-ind-motif" libelle="Motif" valeur=motif options=MOTIFS.map(|(a, b)| (a.to_string(), b.to_string())).to_vec()/>
            {move || cours.get().and_then(Result::ok).map(|l| {
                let mut options = vec![(String::new(), "Aucun".to_string())];
                options.extend(l.iter().map(|c| (c.id.to_string(), format!("{} · {}", c.cible_code, c.libelle))));
                view! {
                    <Selection id="epu-ind-ajouter" libelle="Cours à ajouter" valeur=ajouter options=options.clone()/>
                    <Selection id="epu-ind-retirer" libelle="Cours à retirer" valeur=retirer options=options/>
                }
            })}
            <ChampTexte id="epu-ind-du" libelle="À partir du (demain si vide)" valeur=du genre="date"/>
            <ChampTexte id="epu-ind-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(envoyer)>"Appliquer"</Bouton>
            <RetourEcriture ecriture=ecr/>
        </section>
        </Show>
    }
}
