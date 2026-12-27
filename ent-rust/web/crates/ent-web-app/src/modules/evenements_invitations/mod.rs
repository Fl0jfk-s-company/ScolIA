//! Invitations à un événement de l'agenda (socle 17, AN4).
//!
//! - équipe : `/web/evenements-invitations` (`equipe.rs`) ;
//! - invité avec compte : `/web/mes-invitations-evenements`.
//!
//! Droits, places, liste d'attente et date limite sont décidés par le serveur.

mod equipe;

use ent_web_api::types_evenements_invitations::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    use_notifications, Bouton, ChampTexte, EnTetePage, EtatVide, Notifications, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

pub use equipe::PageEvenementsInvitations;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::date_heure_paris;
use crate::noyau::{reconnexion, session};

/// Exécute un geste : message de retour, puis rechargement s'il a réussi.
fn geste<F>(notifications: Notifications, recharger: Callback<()>, message: &'static str, f: F)
where
    F: std::future::Future<Output = Result<(), ApiError>> + 'static,
{
    spawn_local(async move {
        match f.await {
            Ok(()) => {
                notifications.succes(message);
                recharger.run(());
            }
            Err(ApiError::NonConnecte) => {
                reconnexion::signaler_session_perdue();
                notifications.info(reconnexion::MESSAGE_SESSION_EXPIREE);
            }
            Err(e) => {
                notifications.info(e.message_utilisateur());
            }
        }
    })
}

fn libelle_reponse(etat: &str) -> &'static str {
    match etat {
        "vient" => "Vient",
        "ne_vient_pas" => "Ne vient pas",
        "attente" => "Sur liste d'attente",
        _ => "Sans réponse",
    }
}

#[component]
pub fn PageMesInvitationsEvenements() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().mes_invitations_evenements().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <Title text="Mes invitations"/>
        <EnTetePage titre="Mes invitations" sous_titre="Événements de l'établissement".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des invitations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune invitation" message="Aucun événement à venir."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|i| view! { <li><Invitation invitation=i recharger=recharger/></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Invitation(invitation: MonInvitationDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = invitation.id;
    let accompagnants = RwSignal::new(invitation.accompagnants.to_string());
    let repondre = move |vient: bool| {
        Callback::new(move |_| {
            let b = ReponseInvitationBody {
                vient,
                accompagnants: accompagnants.get_untracked().trim().parse().unwrap_or(0),
            };
            geste(
                notifications,
                recharger,
                "Réponse enregistrée.",
                async move {
                    session::client()
                        .repondre_invitation_evenement(id, &b)
                        .await
                        .map(|_| ())
                },
            );
        })
    };
    let quand = match &invitation.lieu {
        Some(l) => format!("{} — {l}", date_heure_paris(invitation.debut)),
        None => date_heure_paris(invitation.debut),
    };
    view! {
        <h2>{invitation.titre.clone()}</h2>
        <p>{quand}</p>
        <p>{invitation.message.clone()}</p>
        <p><strong>{libelle_reponse(&invitation.etat)}</strong></p>
        {invitation.repondre_avant.map(|d| view! { <p>{format!("Réponse attendue avant le {}", date_heure_paris(d))}</p> })}
        {if invitation.close {
            view! { <p>"Les réponses sont closes ; contactez le secrétariat pour un changement."</p> }.into_any()
        } else {
            view! {
                {(invitation.accompagnants_max > 0).then(|| view! {
                    <ChampTexte
                        id=format!("acc-{id}")
                        libelle=format!("Personnes qui m'accompagnent ({} au plus)", invitation.accompagnants_max)
                        valeur=accompagnants
                        genre="number"
                    />
                })}
                <Bouton on_click=repondre(true)>"Je viens"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=repondre(false)>"Je ne viens pas"</Bouton>
            }.into_any()
        }}
    }
}
