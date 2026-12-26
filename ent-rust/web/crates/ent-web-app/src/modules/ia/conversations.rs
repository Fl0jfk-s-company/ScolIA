//! **Mes conversations avec l'assistant** (socle 30, lot CH5c) : liste, ouverture, effacement, préférences, formation et consommation.
//!
//! Règles d'écran : seule la personne voit ses conversations (le serveur filtre sur le propriétaire) ; le texte est rendu **en texte**,
//! jamais en HTML ; **rien n'est gardé dans le navigateur** (la conversation est relue en base à chaque ouverture) ; l'échéance
//! d'effacement est affichée ; la mention « assistant automatique » est toujours visible.

use ent_web_api::ia_types::{
    ConsommationIaDto, ConversationCompleteIaDto, ConversationIaDto, NouveauMessageIaDto,
    NouvelleConversationIaDto, PreferenceIaDto,
};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    auteur_lisible, libelle_ton, message_recevable, titre_affiche, MESSAGE_IA_MAX, TONS,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

const MENTION: &str = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser.";

#[component]
pub fn PageConversationsIa() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ouverte = RwSignal::new(None::<Uuid>);
    let etat = LocalResource::new(|| async { session::client().ia_etat().await });
    let charge = LocalResource::new(move || {
        let _ = version.get();
        async {
            let c = session::client();
            let l = c.ia_conversations().await?;
            let u = c.ia_consommation().await?;
            let p = c.ia_preferences().await?;
            Ok::<_, ent_web_api::ApiError>((l, u, p))
        }
    });
    view! {
        <Title text="Mes conversations avec l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Mes conversations".to_string()
            sous_titre="Seul vous voyez vos conversations. Elles sont effacées automatiquement à l'échéance affichée, et vous pouvez les effacer à tout moment.".to_string()
        />
        <Alerte niveau=Niveau::Info titre=MENTION.to_string()/>
        {move || match charge.get() {
            _ if matches!(etat.get(), Some(Ok(ref e)) if !e.actif) => view! {
                <EtatVide titre="L'assistant n'est pas activé" message="L'administrateur de l'établissement peut l'activer. L'ENT fonctionne normalement sans lui."/>
            }.into_any(),
            _ if matches!(etat.get(), Some(Ok(ref e)) if e.formation_a_suivre) => view! {
                <super::formation::CarteFormation on_suivie=Callback::new(move |_| {
                    etat.refetch();
                    version.update(|v| *v += 1);
                })/>
            }.into_any(),
            None => view! { <Squelette lignes=4 libelle="Chargement de vos conversations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok((l, u, p))) => view! {
                <Consommation u=u/>
                <ListeConversations liste=l ouverte=ouverte version=version/>
                {move || ouverte.get().map(|id| view! { <Conversation id=id version=version ouverte=ouverte/> })}
                <Preferences p=p version=version/>
            }.into_any(),
        }}
    }
}

#[component]
fn Consommation(u: ConsommationIaDto) -> impl IntoView {
    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-usage">
            <h2 id="ia-usage">"Mon usage"</h2>
            <p>{format!("Demandes avec modèle aujourd'hui : {} sur {} ({} restante(s)). Seules ces demandes sont limitées : le reste de l'ENT n'a pas de quota.",
                u.appels_aujourdhui, u.quota_jour, u.quota_restant)}</p>
        </section>
    }
}

/// Copie personnelle de toutes mes conversations (seule la personne les voit : le fichier part de son navigateur).
#[component]
fn Export() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let exporter = move |_| {
        ecriture.lancer(async move {
            let c = session::client();
            let mut tout = Vec::new();
            for conv in c.ia_conversations().await? {
                tout.push(c.ia_conversation(conv.id).await?);
            }
            let texte = super::modele::export_conversations(&tout);
            enregistrer_telechargement(
                "mes-conversations-assistant.txt",
                "text/plain;charset=utf-8",
                texte.as_bytes(),
            )
            .map_err(ent_web_api::ApiError::Decodage)?;
            Ok("Fichier téléchargé. Il contient vos échanges : rangez-le en lieu sûr.".to_string())
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(exporter)>"Télécharger mes conversations"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn ListeConversations(
    liste: Vec<ConversationIaDto>,
    ouverte: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let creer = move |_| {
        let b = NouvelleConversationIaDto {
            eleve_id: None,
            titre: titre.get().trim().to_string(),
        };
        titre.set(String::new());
        ecriture.lancer(async move {
            session::client().ia_creer_conversation(&b).await.map(|r| {
                if let Some(id) = r
                    .get("id")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok())
                {
                    ouverte.set(Some(id));
                }
                "Conversation ouverte.".to_string()
            })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-liste">
            <h2 id="ia-liste">"Conversations"</h2>
            {(!liste.is_empty()).then(|| view! { <Export/> })}
            <ChampTexte id="ia-nouveau-titre".to_string() libelle="Titre (facultatif)".to_string() valeur=titre
                aide="Pas de nom d'élève dans le titre.".to_string()/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(creer)>"Ouvrir une conversation"</Bouton>
            {if liste.is_empty() {
                view! { <EtatVide titre="Aucune conversation" message="Ouvrez-en une pour commencer."/> }.into_any()
            } else {
                view! {
                    <ul class="ia-taches">
                        {liste.into_iter().map(|c| {
                            let id = c.id;
                            view! {
                                <li class="ia-tache">
                                    <span class="ia-tache-nom">{titre_affiche(&c.titre)}</span>
                                    <span>{format!("effacée le {}", c.effacer_apres.format("%d/%m/%Y"))}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>"Ouvrir"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Conversation(
    id: Uuid,
    version: RwSignal<u32>,
    ouverte: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let rechargement = RwSignal::new(0u32);
    let charge = LocalResource::new(move || {
        let _ = rechargement.get();
        async move { session::client().ia_conversation(id).await }
    });
    view! {
        {move || match charge.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la conversation…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
            }.into_any(),
            Some(Ok(c)) => view! { <CorpsConversation c=c rechargement=rechargement version=version ouverte=ouverte/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsConversation(
    c: ConversationCompleteIaDto,
    rechargement: RwSignal<u32>,
    version: RwSignal<u32>,
    ouverte: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let id = c.conversation.id;
    let texte = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| rechargement.update(|v| *v += 1)));
    let envoyer = move |_| {
        if let Err(m) = message_recevable(&texte.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = NouveauMessageIaDto {
            texte: texte.get().trim().to_string(),
        };
        texte.set(String::new());
        ecriture.lancer(async move {
            let r = session::client().ia_ajouter_message(id, &b).await;
            // Le message est enregistré même quand la réponse est refusée : on le montre, pour qu'il ne soit pas ressaisi.
            if let Err(e) = &r {
                rechargement.update(|v| *v += 1);
                // Rien n'a été enregistré : la saisie est rendue à la personne.
                if super::modele::message_non_enregistre(e) {
                    texte.set(b.texte.clone());
                }
            }
            r.map(|v| super::modele::retour_message(&v, MENTION))
        });
    };
    let effacer = Ecriture::nouveau(Callback::new(move |_| {
        ouverte.set(None);
        version.update(|v| *v += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <RetourEcriture ecriture=effacer/>
        <section class="classe-section ia-section" aria-labelledby="ia-conv">
            <h2 id="ia-conv">{titre_affiche(&c.conversation.titre)}</h2>
            <p class="ia-mention">{c.mention.clone()}</p>
            <ol class="ia-messages">
                {c.messages.into_iter().map(|m| view! {
                    <li class="ia-message">
                        <strong>{auteur_lisible(&m.auteur)}</strong>
                        // Rendu en texte seulement : jamais de HTML.
                        <p class="ia-reponse">{m.contenu}</p>
                    </li>
                }).collect_view()}
            </ol>
            <ZoneTexte id="ia-message".to_string() libelle="Votre message".to_string() valeur=texte requis=true
                aide=format!("{MESSAGE_IA_MAX} caractères au plus. Le message est enregistré dans cette conversation ; l'assistant répond à la suite.")/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>"Enregistrer le message"</Bouton>
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Effacer la conversation"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(None))>"Fermer"</Bouton>
            <Confirmation ouvert=confirmer id="ia-effacer".to_string() titre="Effacer cette conversation ?".to_string()
                message="Les messages seront définitivement effacés.".to_string() libelle_confirmer="Effacer".to_string() danger=true
                on_confirmer=Callback::new(move |_| {
                    effacer.lancer(async move {
                        session::client().ia_effacer_conversation(id).await.map(|_| "Conversation effacée.".to_string())
                    });
                })/>
        </section>
    }
}

#[component]
fn Preferences(p: PreferenceIaDto, version: RwSignal<u32>) -> impl IntoView {
    let ton = RwSignal::new(p.ton.clone());
    let langue = RwSignal::new(p.langue.clone());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let enregistrer = move |_| {
        let b = PreferenceIaDto {
            ton: ton.get(),
            langue: langue.get().trim().to_lowercase(),
        };
        ecriture.lancer(async move {
            session::client()
                .ia_poser_preferences(&b)
                .await
                .map(|_| "Préférences enregistrées.".to_string())
        });
    };
    let formation = Ecriture::nouveau(Callback::new(|_| {}));
    let suivie = move |_| {
        formation.lancer(async move {
            session::client()
                .ia_formation_suivie()
                .await
                .map(|_| "Formation enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <RetourEcriture ecriture=formation/>
        <section class="classe-section ia-section" aria-labelledby="ia-prefs">
            <h2 id="ia-prefs">"Mes préférences"</h2>
            <Selection id="ia-ton".to_string() libelle="Ton des réponses".to_string() valeur=ton
                options=TONS.iter().map(|t| (t.to_string(), libelle_ton(t))).collect()/>
            <ChampTexte id="ia-langue".to_string() libelle="Langue de réponse (code à deux lettres, ex. fr)".to_string() valeur=langue/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            <h3>"Formation à l'usage de l'assistant"</h3>
            <p>"L'assistant peut se tromper : relisez toujours ses propositions, ne lui confiez aucune donnée de santé ni aucun nom d'élève, et gardez la décision. L'établissement peut exiger que vous ayez pris connaissance de ces règles."</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(suivie)>"J'ai pris connaissance de ces règles"</Bouton>
        </section>
    }
}
