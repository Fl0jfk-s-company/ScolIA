//! Écritures vers l'API depuis un écran : une action à la fois, retour annoncé (notification et
//! zone `aria-live`), erreur visible dans la page, arrêt sur 401 (reconnexion), rechargement ensuite.

use ent_web_api::ApiError;
use ent_web_ui::{use_notifications, Alerte, Annonce, Niveau, Notifications};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::reconnexion;

/// Message d'échec d'une écriture ; une session perdue ouvre la fenêtre de reconnexion.
pub fn message_echec(e: ApiError) -> String {
    match e {
        ApiError::NonConnecte => {
            reconnexion::signaler_session_perdue();
            reconnexion::MESSAGE_SESSION_EXPIREE.to_string()
        }
        autre => autre.message_utilisateur(),
    }
}

/// Contexte d'une écriture : une action à la fois, retour annoncé (notification + zone `aria-live`),
/// erreur visible dans la page, rechargement des données ensuite.
#[derive(Clone, Copy)]
pub struct Ecriture {
    pub en_cours: RwSignal<bool>,
    pub erreur: RwSignal<Option<String>>,
    pub annonce: RwSignal<String>,
    notifications: Notifications,
    recharger: Callback<()>,
}

impl Ecriture {
    pub fn nouveau(recharger: Callback<()>) -> Self {
        Self {
            en_cours: RwSignal::new(false),
            erreur: RwSignal::new(None),
            annonce: RwSignal::new(String::new()),
            notifications: use_notifications(),
            recharger,
        }
    }

    /// Une saisie manque : le dire à l'endroit des erreurs, au lieu d'abandonner sans rien montrer.
    pub fn manque(&self, message: &str) {
        self.erreur.set(Some(message.to_string()));
    }

    /// Lance l'écriture (ignorée si une autre est en cours). `Ok(message)` : confirmation annoncée.
    pub fn lancer<F>(&self, futur: F)
    where
        F: std::future::Future<Output = Result<String, ApiError>> + 'static,
    {
        self.lancer_ou_relire(futur, None)
    }

    /// Même chose pour une écriture qui se doublerait si on la refaisait. Réponse perdue : elle est peut-être passée ; l'écran se
    /// relit et affiche `consigne`, plutôt que d'inviter à recommencer.
    pub fn lancer_unique<F>(&self, consigne: &'static str, futur: F)
    where
        F: std::future::Future<Output = Result<String, ApiError>> + 'static,
    {
        self.lancer_ou_relire(futur, Some(consigne))
    }

    fn lancer_ou_relire<F>(&self, futur: F, consigne: Option<&'static str>)
    where
        F: std::future::Future<Output = Result<String, ApiError>> + 'static,
    {
        if self.en_cours.get_untracked() {
            return;
        }
        self.erreur.set(None);
        self.en_cours.set(true);
        let ctx = *self;
        spawn_local(async move {
            match futur.await {
                Ok(message) => {
                    ctx.notifications.succes(message.clone());
                    ctx.annonce.set(message);
                    // La page a pu être quittée : ne pas paniquer sur un rappel libéré.
                    let _ = ctx.recharger.try_run(());
                }
                Err(e) => match consigne.filter(|_| reponse_perdue(&e)) {
                    Some(c) => {
                        ctx.erreur.set(Some(c.to_string()));
                        let _ = ctx.recharger.try_run(());
                    }
                    None => ctx.erreur.set(Some(message_echec(e))),
                },
            }
            ctx.en_cours.set(false);
        });
    }
}

/// La demande est partie, sa réponse n'a pas été lue : on ne sait pas si elle a été enregistrée.
fn reponse_perdue(e: &ApiError) -> bool {
    matches!(e, ApiError::Reseau(_) | ApiError::Decodage(_))
}

/// Zone commune : annonce `aria-live` et erreur de la dernière écriture.
#[component]
pub fn RetourEcriture(ecriture: Ecriture) -> impl IntoView {
    view! {
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seule_une_reponse_perdue_laisse_un_doute() {
        assert!(reponse_perdue(&ApiError::Reseau("coupure".into())));
        assert!(!reponse_perdue(&ApiError::Conflit("déjà fait".into())));
        assert!(!reponse_perdue(&ApiError::Interdit(String::new())));
    }
}
