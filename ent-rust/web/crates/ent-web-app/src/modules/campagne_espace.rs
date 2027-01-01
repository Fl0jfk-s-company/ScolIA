//! Canal des listes pendant la campagne (mêmes règles pour toutes, diffusion en une fois) et espace des délégués et de leur
//! classe, validé par un adulte selon le réglage de l'établissement.

use ent_web_api::EspaceClasse;
use ent_web_ui::{Badge, Bouton, Case, Selection, TonEtat, Variante, ZoneTexte};
use leptos::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn CanalListes(election: Uuid, organise: bool) -> impl IntoView {
    let canal =
        LocalResource::new(move || async move { session::client().election_canal(election).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| canal.refetch()));
    let liste = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let deposer = Callback::new(move |_| {
        let Ok(l) = liste.get_untracked().parse::<Uuid>() else {
            return ecriture
                .erreur
                .set(Some("Choisissez la liste.".to_string()));
        };
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .post_json(
                    &format!("/elections-ca/{election}/canal"),
                    json!({ "liste_id": l, "texte": t }),
                )
                .await?;
            texte.set(String::new());
            Ok("Message enregistré : il paraîtra avec ceux des autres listes.".to_string())
        });
    });
    let diffuser = Callback::new(move |_| {
        if !confirmer.get_untracked() {
            return confirmer.set(true);
        }
        confirmer.set(false);
        ecriture.lancer(async move {
            session::client()
                .post_json(
                    &format!("/elections-ca/{election}/canal/diffusion"),
                    json!({}),
                )
                .await?;
            Ok("Messages diffusés aux électeurs.".to_string())
        });
    });
    view! {
        {move || canal.get().and_then(Result::ok).filter(|c| !c.messages.is_empty() || !c.a_deposer.is_empty()).map(|c| {
            let diffuse = c.diffuse_le;
            view! {
                <section aria-label="Messages des listes">
                    <h3>"Messages des listes"</h3>
                    <RetourEcriture ecriture=ecriture/>
                    <p class="champ-aide">{match diffuse {
                        Some(d) => format!("Diffusés le {}.", date_heure_paris(d)),
                        None => "Pas encore diffusés : ils paraîtront tous au même moment.".to_string(),
                    }}</p>
                    <ul class="jvs-liste">{c.messages.into_iter().map(|m| view! { <li><strong>{m.liste}</strong><p class="inst-texte">{m.texte}</p></li> }).collect_view()}</ul>
                    {(!c.a_deposer.is_empty()).then(|| {
                        let mut options = vec![(String::new(), "Choisir…".to_string())];
                        options.extend(c.a_deposer.into_iter().map(|(id, nom)| (id.to_string(), nom)));
                        view! {
                            <Selection id=format!("canal-liste-{election}") libelle="Liste" valeur=liste options=options/>
                            <ZoneTexte id=format!("canal-texte-{election}") libelle="Message (1 500 caractères au plus)" valeur=texte/>
                            <Bouton en_cours=ecriture.en_cours on_click=deposer>"Enregistrer le message"</Bouton>
                        }
                    })}
                    {(organise && diffuse.is_none()).then(|| view! {
                        {move || confirmer.get().then(|| view! { <p role="alert">"La diffusion ne se défait pas : cliquez de nouveau pour confirmer."</p> })}
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=diffuser>"Diffuser tous les messages aux électeurs"</Bouton>
                    })}
                </section>
            }
        })}
    }
}

#[component]
pub fn ReglagesInstances() -> impl IntoView {
    let actuel = LocalResource::new(|| async { session::client().instance_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| actuel.refetch()));
    view! {
        {move || actuel.get().and_then(Result::ok).map(|r| {
            let messages = RwSignal::new(r.messages_par_liste.to_string());
            let modere = RwSignal::new(r.espace_modere);
            let enregistrer = Callback::new(move |_| {
                let n: i16 = messages.get_untracked().parse().unwrap_or(1);
                let m = modere.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .put_instances_reglage(json!({ "messages_par_liste": n, "espace_modere": m }))
                        .await?;
                    Ok("Réglages enregistrés.".to_string())
                });
            });
            view! {
                <details>
                    <summary>"Réglages de la campagne et de l'espace des délégués"</summary>
                    <RetourEcriture ecriture=ecriture/>
                    <Selection id="inst-messages" libelle="Messages par liste et par scrutin" valeur=messages
                        options=(1..=5).map(|n| (n.to_string(), n.to_string())).collect()/>
                    <Case id="inst-modere" libelle="Un adulte valide les messages des élèves avant qu'ils soient visibles" coche=modere/>
                    <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                </details>
            }
        })}
    }
}

#[component]
pub fn EspacesDelegues() -> impl IntoView {
    let espaces = LocalResource::new(|| async { session::client().espaces_delegues().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| espaces.refetch()));
    view! {
        {move || espaces.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-label="Espace des délégués et de la classe">
                <h2 class="vs-section-titre">"Les délégués et leur classe"</h2>
                <RetourEcriture ecriture=ecriture/>
                {l.into_iter().map(|e| view! { <Espace espace=e ecriture=ecriture/> }).collect_view()}
            </section>
        })}
    }
}

#[component]
fn Espace(espace: EspaceClasse, ecriture: Ecriture) -> impl IntoView {
    let classe = espace.classe_id;
    let modere = espace.peut_moderer;
    let texte = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .post_json(
                    &format!("/espaces-delegues/{classe}"),
                    json!({ "texte": t }),
                )
                .await?;
            texte.set(String::new());
            Ok("Message envoyé.".to_string())
        });
    });
    let decider = move |id: Uuid, valider: bool| {
        ecriture.lancer(async move {
            session::client()
                .post_json(
                    &format!("/espaces-delegues/messages/{id}"),
                    json!({ "valider": valider }),
                )
                .await?;
            Ok(if valider {
                "Message validé."
            } else {
                "Message écarté."
            }
            .to_string())
        });
    };
    view! {
        <details>
            <summary>{format!("Classe {}", espace.classe)}</summary>
            <ul class="jvs-liste">{espace.messages.into_iter().map(|m| {
                let id = m.id;
                view! { <li>
                    <p class="champ-aide">{format!("{}, le {}", m.auteur, date_heure_paris(m.cree_le))}</p>
                    <p class="inst-texte">{m.texte}</p>
                    {m.en_attente.then(|| view! { <Badge libelle="En attente de validation" ton=TonEtat::Avertissement/> })}
                    {(modere && m.en_attente).then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(id, true))>"Valider"</Bouton> })}
                    {modere.then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| decider(id, false))>"Écarter"</Bouton> })}
                </li> }
            }).collect_view()}</ul>
            <ZoneTexte id=format!("espace-{classe}") libelle="Écrire à la classe" valeur=texte/>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Envoyer"</Bouton>
        </details>
    }
}
