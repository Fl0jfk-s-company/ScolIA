//! Sur une conversation : signaler un comportement, parcours « information préoccupante », consultation motivée, marque
//! « personnel » ; et, pour une personne restreinte, la bannière et la demande de réexamen.

use ent_web_ui::{
    Alerte, Bouton, Confirmation, Dialogue, Niveau, Selection, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::moderation_modele::{options, MOTIFS_RESTRICTION};
use super::supervision::adresse_supervision;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn ProtectionFil(fil_id: Signal<Option<Uuid>>, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits();
    let moi = session::use_session().moi;
    let role = Signal::derive(move || {
        moi.get()
            .and_then(Result::ok)
            .map(|m| m.role)
            .unwrap_or_default()
    });
    let social = Signal::derive(move || {
        matches!(
            role.get().as_str(),
            "cpe" | "infirmerie" | "psy" | "direction" | "admin"
        )
    });
    let signaler = RwSignal::new(false);
    let preoccupation = RwSignal::new(false);
    let fiche = RwSignal::new(None::<Uuid>);
    let personnes = RwSignal::new(Vec::<(String, String)>::new());
    let vise = RwSignal::new(String::new());
    let motif = RwSignal::new(MOTIFS_RESTRICTION[0].0.to_string());
    let recit = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());

    let ouvrir_signalement = Callback::new(move |_| {
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        ecriture.erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().msgp_personnes(f).await {
                Ok(l) => {
                    vise.set(l.first().map(|p| p.user_id.to_string()).unwrap_or_default());
                    personnes.set(
                        l.into_iter()
                            .map(|p| (p.user_id.to_string(), p.nom))
                            .collect(),
                    );
                    signaler.set(true);
                }
                Err(e) => ecriture
                    .erreur
                    .set(Some(crate::noyau::ecriture::message_echec(e))),
            }
        });
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(f), Ok(v)) = (
            fil_id.get_untracked(),
            Uuid::parse_str(&vise.get_untracked()),
        ) else {
            ecriture.erreur.set(Some("Choisissez la personne.".into()));
            return;
        };
        let (m, r) = (motif.get_untracked(), recit.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .msgp_signaler_comportement(v, Some(f), &m, &r)
                .await?;
            signaler.set(false);
            recit.set(String::new());
            Ok("La direction est saisie.".to_string())
        });
    };
    let declencher = Callback::new(move |_: ()| {
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let eleve = session::client().msgp_information_preoccupante(f).await?;
            fiche.set(Some(eleve));
            Ok("Conversation conservée. Aucun avis n'est envoyé à la famille.".to_string())
        });
    });
    let marquer = move |personnel: bool| {
        let Some(f) = fil_id.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .msgp_marquer_personnel(f, personnel)
                .await?;
            Ok(if personnel {
                "Conversation marquée « personnel »."
            } else {
                "Marque « personnel » retirée."
            }
            .to_string())
        });
    };

    view! {
        <Show when=move || droits.get().messagerie_personnel>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || fiche.get().map(|_| view! {
                <p><a href="/web/suivi/preoccupations">"Rédiger l'information préoccupante"</a></p>
            })}
            <details>
                <summary>"Protection"</summary>
                <div class="msg-suivi-actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=ouvrir_signalement>"Signaler un comportement"</Bouton>
                    <Show when=move || social.get()>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| preoccupation.set(true))>
                            "Information préoccupante"
                        </Bouton>
                    </Show>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| marquer(true))>"Marquer « personnel »"</Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| marquer(false))>"Retirer la marque"</Bouton>
                    <Show when=move || droits.get().direction && fil_id.get().is_some()>
                        <a href=move || fil_id.get().map(adresse_supervision)>"Consultation motivée et export"</a>
                    </Show>
                </div>
            </details>
        </Show>
        <Confirmation ouvert=preoccupation id="msg-preoccupation" titre="Ouvrir le parcours information préoccupante ?"
            message="La conversation est conservée en l'état (plus de retrait). Aucun avis n'est envoyé à la famille. En cas de danger immédiat, appelez le 119, le 17 ou le 112."
            libelle_confirmer="Ouvrir" on_confirmer=declencher/>
        <Dialogue ouvert=signaler titre="Signaler un comportement" id="msg-comportement">
            <form on:submit=envoyer novalidate>
                <p>"La direction est saisie. La personne n'est pas prévenue."</p>
                {move || view! { <Selection id="comportement-personne" libelle="Personne" valeur=vise options=personnes.get()/> }}
                <Selection id="comportement-motif" libelle="Motif" valeur=motif options=options(&MOTIFS_RESTRICTION)/>
                <ZoneTexte id="comportement-recit" libelle="Ce qui s'est passé" valeur=recit desactive=occupe/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| signaler.set(false))>"Annuler"</Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Signaler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Pour une famille ou un élève dont l'envoi est limité : le message neutre de la direction et la demande de réexamen.
#[component]
pub fn BandeauRestriction() -> impl IntoView {
    let droits = use_droits();
    let etat = LocalResource::new(move || {
        let famille = !droits.get().messagerie_personnel && droits.get().messagerie;
        async move {
            if famille {
                session::client().msgp_ma_restriction().await.ok().flatten()
            } else {
                None
            }
        }
    });
    let ouvert = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| etat.refetch()));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client().msgp_demander_reexamen(&t).await?;
            ouvert.set(false);
            Ok("Votre demande est transmise à la direction.".to_string())
        });
    };
    view! {
        {move || etat.get().flatten().map(|r| view! {
            <Alerte niveau=Niveau::Avertissement titre=r.information>
                {r.derniere_reponse.map(|m| view! { <p>"Réponse de la direction : "{m}</p> })}
                {r.demande_en_attente.then(|| view! { <p>"Votre demande de réexamen est en cours."</p> })}
                {r.peut_demander.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Demander un réexamen"</Bouton>
                })}
            </Alerte>
        })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Dialogue ouvert=ouvert titre="Demander un réexamen" id="msg-reexamen">
            <form on:submit=envoyer novalidate>
                <ZoneTexte id="reexamen-texte" libelle="Votre demande" valeur=texte desactive=occupe/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton soumettre=true en_cours=occupe>"Envoyer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
