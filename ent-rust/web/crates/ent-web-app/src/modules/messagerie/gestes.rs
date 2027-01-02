//! Gestes sur une conversation ouverte : signaler, sourdine, et sur ses propres messages corriger ou retirer.
//! Les délais (15 et 10 minutes) et les droits sont jugés par le serveur, dont le message est affiché tel quel.

use ent_web_api::ContexteFil;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Dialogue, LienBouton, Niveau, Selection,
    Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{annonce_signalement, valider_message, CARTES_ACTION, MOTIFS_SIGNALEMENT};
use super::moderation_modele::{options, MOTIFS_LEVEE_GEL};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

/// Sous un message : les raccourcis joints, et pour l'auteur (personnel) de quoi en joindre un.
#[component]
pub fn CartesMessage(message_id: Uuid, mien: bool) -> impl IntoView {
    let droits = use_droits();
    let contexte = use_context::<RwSignal<ContexteFil>>().unwrap_or_default();
    let choix = RwSignal::new(CARTES_ACTION[0].0.to_string());
    // Lu ici : hors du rendu (retour d'un appel), le contexte n'est plus accessible.
    let relire = use_context::<RechargerContexte>();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        if let Some(r) = relire {
            r.0.run(());
        }
    }));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let joindre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = choix.get_untracked();
        ecriture.lancer(async move {
            session::client().joindre_action(message_id, &n).await?;
            Ok("Raccourci joint au message.".to_string())
        });
    };
    let cartes = move || {
        contexte.with(|c| {
            c.cartes
                .iter()
                .filter(|a| a.message_id == message_id)
                .filter_map(|a| CARTES_ACTION.iter().find(|(code, _, _)| *code == a.nature))
                .copied()
                .collect::<Vec<_>>()
        })
    };
    let id = format!("msg-carte-{message_id}");
    view! {
        {move || {
            let personnel = droits.get().messagerie_personnel;
            let l = cartes();
            (!l.is_empty()).then(|| view! {
                <p class="msg-suivi-actions">
                    {l.into_iter().map(|(_, libelle, adresse)| {
                        if personnel {
                            view! { <Badge libelle=format!("Raccourci : {libelle}") ton=TonEtat::Info/> }.into_any()
                        } else {
                            view! { <LienBouton href=adresse variante=Variante::Secondaire>{libelle}</LienBouton> }.into_any()
                        }
                    }).collect_view()}
                </p>
            })
        }}
        <Show when=move || mien && droits.get().messagerie_personnel>
            <details class="msg-carte-joindre">
                <summary>"Joindre un raccourci"</summary>
                <form on:submit=joindre novalidate>
                    <Selection
                        id=id.clone()
                        libelle="Geste attendu"
                        valeur=choix
                        options={CARTES_ACTION.iter().map(|(c, l, _)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}
                    />
                    <Bouton soumettre=true en_cours=occupe taille=Taille::Compacte variante=Variante::Secondaire>"Joindre"</Bouton>
                </form>
            </details>
        </Show>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Relit le contexte (cartes, absences) après un geste.
#[derive(Clone, Copy)]
pub struct RechargerContexte(pub Callback<()>);

/// Sous un message : le signaler, et pour le personnel repartir d'ici sur un nouveau sujet.
#[component]
pub fn GestesLigne(
    fil_id: Uuid,
    message_id: Uuid,
    mien: bool,
    premier: bool,
    recharger: Callback<()>,
) -> impl IntoView {
    let droits = use_droits();
    let navigate = leptos_router::hooks::use_navigate();
    let signaler = RwSignal::new(false);
    let scinder = RwSignal::new(false);
    let motif = RwSignal::new(MOTIFS_SIGNALEMENT[0].0.to_string());
    let sujet = RwSignal::new(String::new());
    let erreur_sujet = RwSignal::new(None::<String>);
    let rappel = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let pose = session::client()
                .signaler_message(fil_id, Some(message_id), &m)
                .await?;
            signaler.set(false);
            let (texte, numero) = annonce_signalement(&pose);
            rappel.set(numero);
            Ok(texte)
        });
    };
    let separer_ici = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = sujet.get_untracked().trim().to_string();
        if s.is_empty() || s.chars().count() > 200 {
            erreur_sujet.set(Some("Indiquez un sujet de 200 caractères au plus.".into()));
            return;
        }
        erreur_sujet.set(None);
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let nouveau = session::client()
                .scinder_conversation(fil_id, message_id, &s)
                .await?;
            scinder.set(false);
            navigate(
                &format!("{}/{nouveau}", crate::noyau::navigation::MESSAGES),
                Default::default(),
            );
            Ok("Nouvelle conversation créée.".to_string())
        });
    };
    let id_signaler = format!("msg-signaler-{message_id}");
    let id_motif = format!("msg-signaler-motif-{message_id}");
    let id_scinder = format!("msg-scinder-{message_id}");
    let id_sujet = format!("msg-scinder-sujet-{message_id}");

    view! {
        <p class="msg-suivi-actions">
            {(!mien).then(|| view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| signaler.set(true))>
                    "Signaler ce message"
                </Bouton>
            })}
            <Show when=move || !premier && droits.get().messagerie_personnel>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| scinder.set(true))>
                    "Nouveau sujet à partir d'ici"
                </Bouton>
            </Show>
        </p>
        {move || rappel.get().map(|n| view! { <Alerte niveau=Niveau::Info titre=n/> })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Dialogue ouvert=signaler titre="Signaler ce message" id=id_signaler>
            <form on:submit=envoyer novalidate>
                <p>"La direction est prévenue. En cas de danger immédiat, appelez le 17 ou le 112."</p>
                <Selection
                    id=id_motif
                    libelle="Motif"
                    valeur=motif
                    options={MOTIFS_SIGNALEMENT
                        .iter()
                        .map(|(c, l)| (c.to_string(), l.to_string()))
                        .collect::<Vec<_>>()}
                />
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| signaler.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Signaler"</Bouton>
                </div>
            </form>
        </Dialogue>
        <Dialogue ouvert=scinder titre="Nouveau sujet à partir de ce message" id=id_scinder>
            <form on:submit=separer_ici novalidate>
                <p>"Ce message et les suivants passent dans une nouvelle conversation, avec les mêmes personnes."</p>
                <ChampTexte id=id_sujet libelle="Sujet" valeur=sujet erreur=erreur_sujet desactive=occupe/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| scinder.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Créer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Fusion (personnel) : une autre conversation du même élève, avec les mêmes personnes, rejoint celle-ci.
#[component]
fn FusionConversation(fil_id: Signal<Option<Uuid>>, recharger: Callback<()>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let choix = RwSignal::new(String::new());
    let candidats = RwSignal::new(None::<Vec<(String, String)>>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let ouvrir = Callback::new(move |_| {
        ouvert.set(true);
        candidats.set(None);
        let Some(courant) = fil_id.get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            match session::client().boite_messages(false).await {
                Ok(fils) => {
                    let eleve = fils.iter().find(|f| f.id == courant).map(|f| f.eleve_id);
                    let liste: Vec<(String, String)> = fils
                        .into_iter()
                        .filter(|f| f.id != courant && Some(f.eleve_id) == eleve)
                        .map(|f| (f.id.to_string(), f.sujet))
                        .collect();
                    choix.set(liste.first().map(|c| c.0.clone()).unwrap_or_default());
                    candidats.set(Some(liste));
                }
                Err(e) => ecriture.erreur.set(Some(e.message_utilisateur())),
            }
        });
    });
    let fusionner = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(garde), Ok(absorbe)) = (
            fil_id.get_untracked(),
            Uuid::parse_str(&choix.get_untracked()),
        ) else {
            return;
        };
        ecriture.lancer(async move {
            let n = session::client()
                .fusionner_conversations(garde, absorbe)
                .await?;
            ouvert.set(false);
            Ok(format!("Conversations fusionnées ({n} message(s) repris)."))
        });
    };

    view! {
        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=ouvrir>"Fusionner avec…"</Bouton>
        <Dialogue ouvert=ouvert titre="Fusionner deux conversations" id="msg-fusion">
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match candidats.get() {
                None => view! { <p>"Recherche des conversations de cet élève…"</p> }.into_any(),
                Some(l) if l.is_empty() => view! { <p>"Aucune autre conversation pour cet élève."</p> }.into_any(),
                Some(l) => view! {
                    <form on:submit=fusionner novalidate>
                        <p>"Les messages de la conversation choisie rejoignent celle-ci. Il faut les mêmes personnes des deux côtés."</p>
                        <Selection id="msg-fusion-choix" libelle="Conversation à reprendre" valeur=choix options=l/>
                        <div class="ui-dialogue__actions">
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                                "Annuler"
                            </Bouton>
                            <Bouton soumettre=true en_cours=occupe>"Fusionner"</Bouton>
                        </div>
                    </form>
                }.into_any(),
            }}
        </Dialogue>
    }
}

/// Responsable (parent) : obtenir sa propre copie d'une conversation partagée avec un autre responsable.
#[component]
fn SeparerConversation(fil_id: Signal<Option<Uuid>>) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    let navigate = leptos_router::hooks::use_navigate();
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let separer = Callback::new(move |_: ()| {
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let copie = session::client().separer_conversation(f).await?;
            navigate(
                &format!("{}/{copie}", crate::noyau::navigation::MESSAGES),
                Default::default(),
            );
            Ok("Vos réponses sont désormais à part.".to_string())
        });
    });
    view! {
        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| confirmer.set(true))>
            "Répondre à part"
        </Bouton>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Confirmation
            ouvert=confirmer
            id="msg-separer"
            titre="Répondre à part ?"
            message="Vous gardez tout l'historique dans une conversation à vous. L'autre responsable ne verra plus vos nouveaux messages."
            libelle_confirmer="Créer ma conversation"
            on_confirmer=separer
        />
    }
}

/// Barre sous la liste des messages : signaler et couper les avis.
#[component]
pub fn GestesConversation(fil_id: Signal<Option<Uuid>>, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits();
    let moi = session::use_session().moi;
    let responsable = Signal::derive(move || {
        moi.get()
            .and_then(Result::ok)
            .is_some_and(|m| m.role == "parent")
    });
    let eleve = Signal::derive(move || {
        moi.get()
            .and_then(Result::ok)
            .is_some_and(|m| m.role == "eleve")
    });
    let quitter = RwSignal::new(false);
    let mention = LocalResource::new(move || {
        let f = fil_id.get();
        async move {
            match f {
                Some(f) => session::client()
                    .mention_encadrement(f)
                    .await
                    .ok()
                    .flatten(),
                None => None,
            }
        }
    });
    let signaler = RwSignal::new(false);
    let lever = RwSignal::new(false);
    let motif_levee = RwSignal::new(MOTIFS_LEVEE_GEL[1].0.to_string());
    let motif = RwSignal::new(MOTIFS_SIGNALEMENT[0].0.to_string());
    let rappel = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let pose = session::client().signaler_conversation(f, &m).await?;
            signaler.set(false);
            let (texte, numero) = annonce_signalement(&pose);
            rappel.set(numero);
            Ok(texte)
        });
    };
    let sourdine = move |muet: bool| {
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().muet_conversation(f, muet).await?;
            Ok(if muet {
                "Vous ne recevrez plus d'avis pour cette conversation.".to_string()
            } else {
                "Les avis de cette conversation sont réactivés.".to_string()
            })
        });
    };

    let lever_gel = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        let m = motif_levee.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            let leve = session::client().lever_gel_conversation(f, &m).await?;
            lever.set(false);
            Ok(if leve {
                "Gel levé.".to_string()
            } else {
                "Cette conversation n'était pas gelée.".to_string()
            })
        });
    };

    view! {
        {move || rappel.get().map(|n| view! { <Alerte niveau=Niveau::Info titre=n/> })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || mention.get().flatten().map(|m| view! { <p class="texte-attenue" role="note">{m}</p> })}
        <div class="msg-suivi-actions">
            <Show when=move || eleve.get()>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| quitter.set(true))>
                    "Quitter la conversation"
                </Bouton>
            </Show>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| sourdine(true))>
                "Couper les avis"
            </Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| sourdine(false))>
                "Réactiver les avis"
            </Bouton>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| signaler.set(true))>
                "Signaler"
            </Bouton>
            <Show when=move || droits.get().messagerie_personnel>
                <FusionConversation fil_id=fil_id recharger=recharger/>
            </Show>
            <Show when=move || responsable.get()>
                <SeparerConversation fil_id=fil_id/>
            </Show>
            <Show when=move || droits.get().direction>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| lever.set(true))>
                    "Lever le gel"
                </Bouton>
            </Show>
        </div>
        <Dialogue ouvert=quitter titre="Quitter la conversation" id="msg-quitter">
            <p>"Vous ne recevrez plus les messages de ce fil. Les fils de la vie scolaire ne se quittent pas."</p>
            <Bouton en_cours=occupe on_click=Callback::new(move |_| {
                let Some(f) = fil_id.get_untracked() else {
                    return;
                };
                ecriture.lancer(async move {
                    session::client().sortir_conversation(f).await?;
                    quitter.set(false);
                    Ok("Vous avez quitté la conversation.".to_string())
                });
            })>"Quitter"</Bouton>
        </Dialogue>
        <Dialogue ouvert=lever titre="Lever le gel de la conversation" id="msg-lever-gel">
            <form on:submit=lever_gel novalidate>
                <Selection id="msg-lever-motif" libelle="Motif" valeur=motif_levee options=options(&MOTIFS_LEVEE_GEL) desactive=occupe/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lever.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Lever le gel"</Bouton>
                </div>
            </form>
        </Dialogue>
        <Dialogue ouvert=signaler titre="Signaler cette conversation" id="msg-signaler">
            <form on:submit=envoyer novalidate>
                <p>"La direction est prévenue. En cas de danger immédiat, appelez le 17 ou le 112."</p>
                <Selection
                    id="msg-signaler-motif"
                    libelle="Motif"
                    valeur=motif
                    options={MOTIFS_SIGNALEMENT
                        .iter()
                        .map(|(c, l)| (c.to_string(), l.to_string()))
                        .collect::<Vec<_>>()}
                />
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| signaler.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Signaler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Sous un message que l'on a écrit : corriger (15 minutes, si personne ne l'a lu) ou retirer (10 minutes).
#[component]
pub fn GestesMessage(message_id: Uuid, corps: String, recharger: Callback<()>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let retrait = RwSignal::new(false);
    let initial = corps.clone();
    let texte = RwSignal::new(corps);
    let erreur_texte = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let corriger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_message(&texte.get_untracked()) {
            Err(m) => erreur_texte.set(Some(m)),
            Ok(t) => {
                erreur_texte.set(None);
                ecriture.lancer(async move {
                    session::client().corriger_message(message_id, &t).await?;
                    ouvert.set(false);
                    Ok("Message corrigé.".to_string())
                });
            }
        }
    };
    let retirer = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client().retirer_message(message_id).await?;
            Ok("Message retiré.".to_string())
        });
    });
    let id_dialogue = format!("msg-corriger-{message_id}");
    let id_champ = format!("msg-corriger-texte-{message_id}");
    let id_retrait = format!("msg-retirer-{message_id}");

    view! {
        <p class="msg-suivi-actions">
            <Bouton
                variante=Variante::Discret
                taille=Taille::Compacte
                on_click=Callback::new(move |_| {
                    texte.set(initial.clone());
                    ouvert.set(true);
                })
            >
                "Corriger"
            </Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| retrait.set(true))>
                "Retirer"
            </Bouton>
        </p>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Dialogue ouvert=ouvert titre="Corriger le message" id=id_dialogue>
            <form on:submit=corriger novalidate>
                <ZoneTexte id=id_champ libelle="Votre message" valeur=texte erreur=erreur_texte desactive=occupe/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
                </div>
            </form>
        </Dialogue>
        <Confirmation
            ouvert=retrait
            id=id_retrait
            titre="Retirer ce message ?"
            message="Il ne sera plus lisible par les destinataires ; l'établissement en garde la trace."
            libelle_confirmer="Retirer"
            danger=true
            on_confirmer=retirer
        />
    }
}
