//! Invitations de responsables restées sans suite (EQ055) : la liste, et le renvoi d'un clic.

use ent_web_api::types_inscriptions::{InvitationARenvoyerDto, RenvoiInvitationBody};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionInvitations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().invitations_a_renvoyer().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des invitations…"/> }.into_any(),
            // Sans le droit de gérer les inscriptions, la section n'apparaît pas.
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <section aria-labelledby="ins-invitations" class="pile">
                    <h2 id="ins-invitations">"Invitations à renvoyer"</h2>
                    <ul class="pile">
                        {l.into_iter().map(|i| view! { <LigneInvitation invitation=i recharger=recharger/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneInvitation(invitation: InvitationARenvoyerDto, recharger: Callback<()>) -> impl IntoView {
    let id = invitation.id;
    let email = RwSignal::new(invitation.email.clone());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let renvoyer = move |_| {
        en_cours.set(true);
        erreur.set(None);
        let body = RenvoiInvitationBody {
            email: Some(email.get_untracked()),
        };
        spawn_local(async move {
            match session::client().renvoyer_invitation(id, &body).await {
                Ok(()) => recharger.run(()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    let fin = invitation.expire_le.format("%d/%m/%Y");
    let etat = if invitation.expiree {
        format!("expirée le {fin}")
    } else {
        format!("expire le {fin}")
    };
    view! {
        <li class="carte pile">
            <p>
                <strong>{invitation.responsable.clone()}</strong>
                {format!(" · pour {} · {etat}", invitation.eleve)}
            </p>
            <ChampTexte id=format!("ins-inv-{id}") libelle="Adresse" valeur=email genre="email"/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || en_cours.get())
                on_click=Callback::new(renvoyer)>"Renvoyer l'invitation"</Bouton>
        </li>
    }
}
