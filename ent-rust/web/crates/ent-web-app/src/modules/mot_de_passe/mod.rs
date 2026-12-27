//! Mot de passe oublié et choix d'un nouveau mot de passe (pages publiques). Les adresses sont celles que le serveur
//! met dans ses e-mails (`/reset-mot-de-passe?token=…`), qui sert aussi à activer les comptes des familles et des
//! élèves. La demande répond toujours de la même façon, pour ne pas révéler l'existence d'un compte.

mod activer;
pub mod modele;

pub use activer::PageActiver;

use ent_web_ui::{
    Alerte, Annonce, Bouton, ChampTexte, Icone, LienBouton, Niveau, NomIcone, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use crate::noyau::session;
use modele::{jeton_valide, message_refus, valider_email, valider_nouveau, MESSAGE_DEMANDE_NEUTRE};

/// Cadre commun des pages publiques de compte : marque, titre, carte.
#[component]
fn CadrePublic(titre: &'static str, children: Children) -> impl IntoView {
    view! {
        <Title text=titre/>
        <Meta name="robots" content="noindex"/>
        <main id="contenu" class="connexion">
            <div class="connexion__marque">
                <span class="connexion__logo"><Icone nom=NomIcone::Ecole/></span>
                <p class="connexion__etab">"ScolIA"</p>
                <h1>{titre}</h1>
            </div>
            <div class="connexion__carte">{children()}</div>
            <p class="connexion__pied"><a href="/web/connexion">"Retour à la connexion"</a></p>
        </main>
    }
}

/// `/mot-de-passe-oublie`.
#[component]
pub fn PageMotDePasseOublie() -> impl IntoView {
    let email = RwSignal::new(String::new());
    let erreur_email = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let envoyee = RwSignal::new(false);
    let en_cours = RwSignal::new(false);
    let annonce = RwSignal::new(String::new());

    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let adresse = match valider_email(&email.get_untracked()) {
            Ok(a) => a,
            Err(m) => {
                erreur_email.set(Some(m.into()));
                annonce.set(m.into());
                return;
            }
        };
        erreur_email.set(None);
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().demander_reinitialisation(&adresse).await;
            en_cours.set(false);
            match r {
                Ok(()) => {
                    envoyee.set(true);
                    annonce.set(MESSAGE_DEMANDE_NEUTRE.into());
                }
                Err(e) => {
                    let m = e.message_utilisateur();
                    annonce.set(m.clone());
                    erreur.set(Some(m));
                }
            }
        });
    };

    view! {
        <CadrePublic titre="Mot de passe oublié">
            {move || {
                if envoyee.get() {
                    view! {
                        <Alerte niveau=Niveau::Succes titre=MESSAGE_DEMANDE_NEUTRE.to_string()/>
                        <p class="connexion__aide">
                            "Rien reçu après quelques minutes ? Vérifiez l'adresse saisie, ou demandez à votre établissement de vous renvoyer une invitation."
                        </p>
                    }.into_any()
                } else {
                    view! {
                        <p>"Indiquez l'adresse e-mail de votre compte. Nous vous envoyons un lien pour choisir un nouveau mot de passe."</p>
                        <form class="connexion__formulaire" on:submit=soumettre novalidate=true>
                            <ChampTexte
                                id="oubli-email"
                                libelle="Adresse e-mail"
                                valeur=email
                                genre="email"
                                requis=true
                                autocomplete="email"
                                erreur=Signal::derive(move || erreur_email.get())
                            />
                            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                            <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>
                                "Recevoir le lien"
                            </Bouton>
                        </form>
                    }.into_any()
                }
            }}
            <Annonce message=Signal::derive(move || annonce.get())/>
        </CadrePublic>
    }
}

fn masquer_jeton_de_l_adresse() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.replace_state_with_url(
                &leptos::wasm_bindgen::JsValue::NULL,
                "",
                Some("/reset-mot-de-passe"),
            );
        }
    }
}

/// `/reset-mot-de-passe?token=…` : choix du mot de passe (réinitialisation ou première activation).
#[component]
pub fn PageNouveauMotDePasse() -> impl IntoView {
    let query = use_query_map();
    let jeton = StoredValue::new(jeton_valide(query.read_untracked().get("token").as_deref()));
    Effect::new(move |_| masquer_jeton_de_l_adresse());

    let mdp = RwSignal::new(String::new());
    let conf = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let fini = RwSignal::new(false);
    let en_cours = RwSignal::new(false);
    let annonce = RwSignal::new(String::new());

    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let Some(j) = jeton.get_value() else { return };
        let saisie = mdp.get_untracked();
        if let Err(m) = valider_nouveau(&saisie, &conf.get_untracked()) {
            erreur.set(Some(m.into()));
            annonce.set(m.into());
            return;
        }
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client()
                .reinitialiser_mot_de_passe(&j, &saisie)
                .await;
            en_cours.set(false);
            match r {
                Ok(()) => {
                    mdp.set(String::new());
                    conf.set(String::new());
                    fini.set(true);
                    annonce.set("Mot de passe enregistré.".into());
                }
                Err(e) => {
                    let m = message_refus(&e);
                    annonce.set(m.clone());
                    erreur.set(Some(m));
                }
            }
        });
    };

    view! {
        <CadrePublic titre="Choisir mon mot de passe">
            {move || {
                if fini.get() {
                    return view! {
                        <Alerte niveau=Niveau::Succes titre="Votre mot de passe est enregistré.">
                            <p>"Vos autres sessions ont été fermées. Connectez-vous avec ce mot de passe."</p>
                        </Alerte>
                        <p><LienBouton href="/web/connexion" variante=Variante::Primaire>"Aller à la connexion"</LienBouton></p>
                    }.into_any();
                }
                if jeton.get_value().is_none() {
                    return view! {
                        <Alerte niveau=Niveau::Erreur titre="Ce lien est incomplet ou invalide.">
                            <p>"Ouvrez le lien depuis l'e-mail reçu, sans le modifier, ou demandez-en un nouveau."</p>
                        </Alerte>
                        <p><a href="/mot-de-passe-oublie">"Demander un nouveau lien"</a></p>
                    }.into_any();
                }
                view! {
                    <form class="connexion__formulaire" on:submit=soumettre novalidate=true>
                        <ChampTexte id="mdp-nouveau" libelle="Nouveau mot de passe" valeur=mdp genre="password" requis=true
                            autocomplete="new-password" aide="10 caractères au moins. Une phrase facile à retenir convient très bien."/>
                        <ChampTexte id="mdp-confirmation" libelle="Confirmer le mot de passe" valeur=conf genre="password" requis=true
                            autocomplete="new-password"/>
                        {move || erreur.get().map(|m| view! {
                            <Alerte niveau=Niveau::Erreur titre=m>
                                <p><a href="/mot-de-passe-oublie">"Demander un nouveau lien"</a></p>
                            </Alerte>
                        })}
                        <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>
                            "Enregistrer"
                        </Bouton>
                    </form>
                }.into_any()
            }}
            <Annonce message=Signal::derive(move || annonce.get())/>
        </CadrePublic>
    }
}
