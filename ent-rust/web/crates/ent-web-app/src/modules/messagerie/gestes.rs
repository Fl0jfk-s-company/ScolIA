//! Gestes sur une conversation ouverte : signaler, sourdine, et sur ses propres messages corriger ou retirer.
//! Les délais (15 et 10 minutes) et les droits sont jugés par le serveur, dont le message est affiché tel quel.

use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Dialogue, Niveau, Selection, Taille, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{annonce_signalement, valider_message, MOTIFS_SIGNALEMENT};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

/// Barre sous la liste des messages : signaler et couper les avis.
#[component]
pub fn GestesConversation(fil_id: Signal<Option<Uuid>>, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits();
    let signaler = RwSignal::new(false);
    let lever = RwSignal::new(false);
    let motif_levee = RwSignal::new(String::new());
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
            motif_levee.set(String::new());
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
        <div class="msg-suivi-actions">
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| sourdine(true))>
                "Couper les avis"
            </Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| sourdine(false))>
                "Réactiver les avis"
            </Bouton>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| signaler.set(true))>
                "Signaler"
            </Bouton>
            <Show when=move || droits.get().direction>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| lever.set(true))>
                    "Lever le gel"
                </Bouton>
            </Show>
        </div>
        <Dialogue ouvert=lever titre="Lever le gel de la conversation" id="msg-lever-gel">
            <form on:submit=lever_gel novalidate>
                <ChampTexte id="msg-lever-motif" libelle="Motif" valeur=motif_levee desactive=occupe/>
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
