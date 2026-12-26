//! Lien d'embauche (socle 49, RH2d) : `/web/embauche#<jeton>`, page publique du futur salarié. Le jeton est dans le
//! fragment de l'adresse (jamais envoyé au serveur ni journalisé), retiré de la barre dès l'arrivée, envoyé dans le corps.
//! Sans lien valide, rien n'est affiché.

use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::{Meta, Title};

use crate::noyau::session;

/// Lit le fragment puis l'efface de l'adresse.
fn prendre_jeton() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let jeton = window().location().hash().unwrap_or_default();
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.replace_state_with_url(
                &leptos::wasm_bindgen::JsValue::NULL,
                "",
                Some("/web/embauche"),
            );
        }
        jeton.trim_start_matches('#').to_string()
    }
    #[cfg(not(target_arch = "wasm32"))]
    String::new()
}

#[component]
pub fn PageEmbauche() -> impl IntoView {
    let jeton = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if jeton.get_untracked().is_none() {
            jeton.set(Some(prendre_jeton()));
        }
    });
    let apercu = LocalResource::new(move || {
        let j = jeton.get();
        async move {
            match j {
                None => None,
                Some(j) => Some(session::client().embauche_consulter(&j).await),
            }
        }
    });
    let champs: [RwSignal<String>; 5] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let [telephone, courriel, adresse, urgence_nom, urgence_telephone] = champs;
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let fini = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        let Some(j) = jeton.get_untracked() else {
            return;
        };
        let v: [String; 5] = champs.map(|c| c.get_untracked());
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r: Result<(), ApiError> = session::client()
                .embauche_repondre(&j, [&v[0], &v[1], &v[2], &v[3], &v[4]])
                .await;
            en_cours.set(false);
            match r {
                Ok(()) => fini.set(true),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        });
    });
    view! {
        <Title text="Dossier d'embauche"/>
        <Meta name="referrer" content="no-referrer"/>
        <main class="rh-section">
            <h1>"Dossier d'embauche"</h1>
            {move || if fini.get() {
                view! { <p role="status">"Merci, vos informations sont transmises. Ce lien ne peut plus servir."</p> }.into_any()
            } else {
                match apercu.get().flatten() {
                    None => view! { <Squelette lignes=3 libelle="Vérification du lien…"/> }.into_any(),
                    Some(Err(_)) => view! { <p role="alert">"Ce lien est invalide, expiré ou déjà utilisé. Demandez-en un nouveau à votre établissement."</p> }.into_any(),
                    Some(Ok(a)) => view! {
                        <p>{format!("{}. {} vous demande vos coordonnées avant le {}. Un seul envoi est possible.", format!("Bonjour {}", a.prenom).trim_end(), a.etablissement, a.expire_le.format("%d/%m/%Y"))}</p>
                        <ChampTexte id="em-tel" libelle="Téléphone" valeur=telephone genre="tel" autocomplete="tel"/>
                        <ChampTexte id="em-mail" libelle="Courriel personnel" valeur=courriel genre="email" autocomplete="email"/>
                        <ChampTexte id="em-adr" libelle="Adresse" valeur=adresse autocomplete="street-address"/>
                        <ChampTexte id="em-unom" libelle="Personne à prévenir" valeur=urgence_nom/>
                        <ChampTexte id="em-utel" libelle="Téléphone de cette personne" valeur=urgence_telephone genre="tel"/>
                        <p class="texte-attenue">"Ces informations servent à votre dossier de salarié. N'envoyez ici ni numéro de sécurité sociale ni coordonnées bancaires."</p>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Primaire en_cours=en_cours on_click=envoyer>"Envoyer"</Bouton>
                    }.into_any(),
                }
            }}
        </main>
    }
}
