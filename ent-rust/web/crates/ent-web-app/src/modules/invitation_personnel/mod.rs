//! Acceptation d'une invitation d'agent (socle 6 P2 ; socle 11 MB3a) : page d'atterrissage du lien
//! `/invitation-personnel?token=…` envoyé par e-mail, aussi ouvert par l'appli mobile (App Links).
//!
//! Ouvrir le lien **n'agit jamais** : l'aperçu (`consulter`) n'a aucun effet, l'acceptation part d'un
//! bouton. Le jeton est retiré de la barre d'adresse dès l'arrivée et n'est jamais affiché.

pub mod modele;

use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Annonce, Bouton, ChampTexte, Icone, LienBouton, Niveau, NomIcone, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::{Meta, Title};
use leptos_router::hooks::use_query_map;

use crate::noyau::session;
use modele::{jeton_valide, message_erreur, parcours, saisie_creation, Parcours};

fn masquer_jeton_de_l_adresse() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.replace_state_with_url(
                &leptos::wasm_bindgen::JsValue::NULL,
                "",
                Some("/invitation-personnel"),
            );
        }
    }
}

/// `/invitation-personnel?token=…`.
#[component]
pub fn PageInvitationPersonnel() -> impl IntoView {
    let query = use_query_map();
    let jeton = StoredValue::new(jeton_valide(query.read_untracked().get("token").as_deref()));
    Effect::new(move |_| masquer_jeton_de_l_adresse());

    let apercu = LocalResource::new(move || async move {
        match jeton.get_value() {
            Some(j) => Some(session::client().consulter_invitation_personnel(&j).await),
            None => None,
        }
    });

    let mdp = RwSignal::new(String::new());
    let conf = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let fini = RwSignal::new(None::<ent_types::personnels::InvitationAccepteeDto>);
    let en_cours = RwSignal::new(false);
    let annonce = RwSignal::new(String::new());

    let accepter = move |par: Parcours| {
        if en_cours.get_untracked() {
            return;
        }
        let Some(j) = jeton.get_value() else { return };
        let saisie = match par {
            Parcours::Rattacher => Ok(ent_web_api::SaisieAcceptation {
                confirmer_rattachement: true,
                ..Default::default()
            }),
            Parcours::Creer { par_qr } => saisie_creation(
                par_qr,
                &mdp.get_untracked(),
                &conf.get_untracked(),
                &email.get_untracked(),
                &nom.get_untracked(),
            ),
        };
        let saisie = match saisie {
            Ok(s) => s,
            Err(m) => {
                erreur.set(Some(m.into()));
                annonce.set(m.into());
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r: Result<_, ApiError> = session::client()
                .accepter_invitation_personnel(&j, &saisie)
                .await;
            en_cours.set(false);
            match r {
                Ok(d) => {
                    mdp.set(String::new());
                    conf.set(String::new());
                    annonce.set("Invitation acceptée.".into());
                    fini.set(Some(d));
                }
                Err(e) => {
                    let m = message_erreur(&e);
                    annonce.set(m.clone());
                    erreur.set(Some(m));
                }
            }
        });
    };

    view! {
        <Title text="Invitation"/>
        <Meta name="robots" content="noindex"/>
        <main id="contenu" class="connexion">
            <div class="connexion__marque">
                <span class="connexion__logo"><Icone nom=NomIcone::Ecole/></span>
                <p class="connexion__etab">"ScolIA"</p>
                <h1>"Rejoindre votre établissement"</h1>
            </div>
            <div class="connexion__carte">
                {move || {
                    if let Some(d) = fini.get() {
                        return view! {
                            <Alerte niveau=Niveau::Succes titre="Invitation acceptée.">
                                {d.passkey_a_enroler.then(|| view! {
                                    <p>"À votre première connexion, vous enregistrerez une passkey : elle est nécessaire pour accéder à votre espace."</p>
                                })}
                                {d.avant_arrivee.then(|| view! {
                                    <p>"Votre accès sera complet à votre date d'arrivée."</p>
                                })}
                            </Alerte>
                            <p>
                                <LienBouton href="/web/connexion" variante=Variante::Primaire>
                                    "Aller à la connexion"
                                </LienBouton>
                            </p>
                        }.into_any();
                    }
                    if jeton.get_value().is_none() {
                        return view! {
                            <Alerte niveau=Niveau::Erreur titre="Ce lien est incomplet ou invalide.">
                                <p>"Ouvrez le lien depuis l'e-mail reçu, sans le modifier."</p>
                            </Alerte>
                        }.into_any();
                    }
                    match apercu.get().map(|mut o| o.take()) {
                        None => view! { <p>"Vérification de l'invitation…"</p> }.into_any(),
                        Some(None) => ().into_any(),
                        Some(Some(Err(e))) => view! {
                            <Alerte niveau=Niveau::Erreur titre=message_erreur(&e)/>
                        }.into_any(),
                        Some(Some(Ok(a))) => {
                            let par = parcours(a.identite_existante, &a.canal);
                            let champs = match par {
                                Parcours::Rattacher => view! {
                                    <p>"Un compte existe déjà pour vous. Connectez-vous avec ce compte, rouvrez ce lien, puis confirmez le rattachement à cet établissement."</p>
                                    <p><LienBouton href="/web/connexion" variante=Variante::Secondaire>"Me connecter"</LienBouton></p>
                                }.into_any(),
                                Parcours::Creer { par_qr } => view! {
                                    {par_qr.then(|| view! {
                                        <ChampTexte id="inv-nom" libelle="Votre nom" valeur=nom requis=true autocomplete="name"/>
                                        <ChampTexte id="inv-email" libelle="Adresse e-mail" valeur=email genre="email" requis=true autocomplete="email"/>
                                    })}
                                    <ChampTexte id="inv-mdp" libelle="Mot de passe" valeur=mdp genre="password" requis=true
                                        autocomplete="new-password" aide="12 caractères au moins."/>
                                    <ChampTexte id="inv-conf" libelle="Confirmer le mot de passe" valeur=conf genre="password"
                                        requis=true autocomplete="new-password"/>
                                }.into_any(),
                            };
                            view! {
                                <p>"Vous êtes invité(e) à rejoindre votre établissement avec le profil « " {a.profil.clone()} " »."</p>
                                {a.avant_arrivee.then(|| view! {
                                    <p>"Votre engagement commence plus tard : l'accès sera réduit jusqu'à votre date d'arrivée."</p>
                                })}
                                <form class="connexion__formulaire" novalidate=true
                                    on:submit=move |ev: leptos::ev::SubmitEvent| { ev.prevent_default(); accepter(par); }>
                                    {champs}
                                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                                    <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>
                                        {if par == Parcours::Rattacher { "Confirmer le rattachement" } else { "Accepter l'invitation" }}
                                    </Bouton>
                                </form>
                            }.into_any()
                        }
                    }
                }}
            </div>
            <Annonce message=Signal::derive(move || annonce.get())/>
        </main>
    }
}
