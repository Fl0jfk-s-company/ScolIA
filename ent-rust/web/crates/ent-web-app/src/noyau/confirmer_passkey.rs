//! Confirmer un geste sensible par passkey au lieu du mot de passe (socle 1, lot A9). À poser sous tout champ « mot de
//! passe actuel » : le bouton remplit le champ avec une preuve à usage unique, valable 5 minutes, que le serveur accepte
//! à la place du mot de passe. Le mot de passe reste possible pour qui n'a pas sa clé sous la main.

use ent_web_ui::{Alerte, Bouton, Icone, Niveau, NomIcone, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::ecriture::message_echec;
use super::session::{self, use_session};
use super::webauthn;

async fn preuve() -> Result<String, String> {
    let client = session::client();
    let defi = client
        .confirmer_passkey_debut()
        .await
        .map_err(message_echec)?;
    let assertion = webauthn::signer_defi(&defi.options).await.map_err(|m| {
        format!("Passkey non validée : {m}. Vous pouvez saisir votre mot de passe.")
    })?;
    client
        .confirmer_passkey_fin(&defi.token, assertion)
        .await
        .map_err(message_echec)
}

/// Rien si le compte n'a pas de passkey.
#[component]
pub fn ConfirmerParPasskey(
    /// Champ « mot de passe actuel » à remplir.
    champ: RwSignal<String>,
) -> impl IntoView {
    let ctx = use_session();
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    // La preuve rendue : tant que le champ la contient encore, elle est prête à servir.
    let rendue = RwSignal::new(String::new());
    let prete = Memo::new(move |_| rendue.with(|r| !r.is_empty() && champ.with(|c| c == r)));
    let demander = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            match preuve().await {
                Ok(p) => {
                    let _ = rendue.try_set(p.clone());
                    let _ = champ.try_set(p);
                }
                Err(m) => {
                    let _ = erreur.try_set(Some(m));
                }
            }
            let _ = en_cours.try_set(false);
        });
    });
    view! {
        {move || {
            ctx.securite
                .get()
                .is_some_and(|m| m.passkey_count > 0)
                .then(|| {
                    view! {
                        <p class="confirmer-passkey">
                            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=en_cours on_click=demander>
                                <Icone nom=NomIcone::Passkey/>
                                "Confirmer avec ma passkey plutôt"
                            </Bouton>
                            <span role="status">{move || prete.get().then_some("Passkey vérifiée, vous pouvez valider.")}</span>
                        </p>
                    }
                })
        }}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}
