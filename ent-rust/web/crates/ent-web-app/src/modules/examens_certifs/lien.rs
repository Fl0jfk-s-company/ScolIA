//! Page sans compte d'une invitation à une cérémonie (`/web/ceremonie-lien`, R-EX30). Le jeton reste dans le fragment et en
//! mémoire ; rien de l'élève n'apparaît avant le code envoyé par courriel.

use ent_web_api::{InvitationParLienDto, LienCeremonieDto};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_location;
use uuid::Uuid;

use crate::modules::orientation::modele::lire_lien_ori;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageCeremonieLien() -> impl IntoView {
    let fragment = use_location().hash;
    let lien = RwSignal::new(None::<(Uuid, String)>);
    let vue = RwSignal::new(None::<LienCeremonieDto>);
    let invitation = RwSignal::new(None::<InvitationParLienDto>);
    let erreur = RwSignal::new(None::<String>);
    let code = RwSignal::new(String::new());
    let accord = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    // Le fragment n'existe que dans le navigateur : il se lit après l'hydratation.
    Effect::new(move |_| {
        let Some((id, jeton)) = lire_lien_ori(&fragment.get()) else {
            erreur.set(Some(
                "Ce lien est incomplet. Ouvrez-le depuis le message reçu.".into(),
            ));
            return;
        };
        lien.set(Some((id, jeton.clone())));
        leptos::task::spawn_local(async move {
            match session::client().examens_lien_ceremonie(id, &jeton).await {
                Ok(v) => {
                    erreur.set(None);
                    vue.set(Some(v));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let demander_code = move |_| {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .examens_lien_ceremonie_code(id, &jeton)
                .await?;
            Ok("Le code vient d'être envoyé à votre adresse.".to_string())
        });
    };
    let ouvrir = move |_| {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        let c = code.get_untracked().trim().to_string();
        leptos::task::spawn_local(async move {
            match session::client()
                .examens_lien_ceremonie_invitation(id, &jeton, &c)
                .await
            {
                Ok(i) => {
                    erreur.set(None);
                    accord.set(i.accord);
                    invitation.set(Some(i));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let repondre = move |presence: &'static str| {
        let (Some((id, jeton)), Some(i)) = (lien.get_untracked(), invitation.get_untracked())
        else {
            return;
        };
        let c = code.get_untracked().trim().to_string();
        let a = i.pour_responsable.then(|| accord.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .examens_lien_ceremonie_repondre(id, &jeton, &c, presence, a)
                .await?;
            Ok("Merci, votre réponse est enregistrée.".to_string())
        });
    };
    view! {
        <Title text="Invitation"/>
        <EnTetePage titre="Votre invitation".to_string() sous_titre="Lien personnel, sans compte.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match (vue.get(), invitation.get()) {
            (Some(v), None) => view! {
                <p><strong>{v.etablissement}</strong></p>
                <p>"Pour voir l'invitation, demandez un code : il est envoyé à votre adresse."</p>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander_code)>"Recevoir un code"</Bouton>
                </div>
                <ChampTexte id="exa-cer-lien-code" libelle="Code reçu (6 chiffres)" valeur=code/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Voir l'invitation"</Bouton>
                </div>
            }.into_any(),
            (_, Some(i)) => view! {
                <h2>{i.titre.clone()}</h2>
                <p>{date_heure_paris(i.a_lieu_le)}{i.lieu.clone().map(|l| format!(" · {l}"))}</p>
                <p>{format!("Invitation pour {}.", i.prenom)}</p>
                {i.pour_responsable.then(|| view! {
                    <Case id="exa-cer-lien-accord" libelle="J'accepte que son nom figure sur la liste publiée des lauréats" coche=accord/>
                })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre("confirmee"))>"Je serai présent"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre("declinee"))>"Je ne pourrai pas venir"</Bouton>
                </div>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
