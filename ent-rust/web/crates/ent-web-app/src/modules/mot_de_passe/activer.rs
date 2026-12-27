//! `/web/activer?e=…#CODE` (MSE-286) : activer son compte avec la lettre de l'établissement. Le code suit un « # » : il n'est jamais
//! envoyé avec l'adresse. Il faut toujours un second code : celui du tableau en classe, ou celui reçu par SMS ou par courriel.

use ent_types::activation_lettre::*;
use ent_web_ui::{Alerte, Annonce, Bouton, Case, ChampTexte, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use super::CadrePublic;
use crate::noyau::session;

/// Code porté par l'adresse, puis effacé de la barre et de l'historique.
fn code_de_l_adresse() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let w = web_sys::window()?;
        let brut = w.location().hash().ok()?;
        let recherche = w.location().search().unwrap_or_default();
        if let Ok(h) = w.history() {
            let _ = h.replace_state_with_url(
                &leptos::wasm_bindgen::JsValue::NULL,
                "",
                Some(&format!("/web/activer{recherche}")),
            );
        }
        let brut = brut.trim_start_matches('#').to_string();
        code_lettre_propre(&brut).map(|_| brut)
    }
    #[cfg(not(target_arch = "wasm32"))]
    None
}

#[component]
pub fn PageActiver() -> impl IntoView {
    let query = use_query_map();
    let etab = StoredValue::new(
        query
            .read_untracked()
            .get("e")
            .and_then(|e| Uuid::parse_str(&e).ok()),
    );
    let navigate = use_navigate();
    let code = RwSignal::new(String::new());
    let en_classe = RwSignal::new(false);
    let seance = RwSignal::new(String::new());
    let envoye_a = RwSignal::new(None::<String>);
    let confirmation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let annonce = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(c) = code_de_l_adresse() {
            code.set(c);
        }
    });

    let refuser = move |m: String| {
        annonce.set(m.clone());
        erreur.set(Some(m));
    };
    let suite = {
        let navigate = navigate.clone();
        move |r: Result<SuiteLettre, ent_web_api::ApiError>| {
            en_cours.set(false);
            match r {
                Ok(SuiteLettre { jeton: Some(j), .. }) => {
                    navigate(
                        &format!("/reset-mot-de-passe?token={j}"),
                        Default::default(),
                    );
                }
                Ok(s) => {
                    confirmation.set(String::new());
                    let a = s.envoye_a.unwrap_or_default();
                    annonce.set(format!("Un code vient d'être envoyé à {a}."));
                    envoye_a.set(Some(a));
                }
                Err(e) => refuser(e.message_utilisateur()),
            }
        }
    };
    let demander = {
        let suite = suite.clone();
        Callback::new(move |_: ()| {
            if en_cours.get_untracked() {
                return;
            }
            let c = code.get_untracked();
            if code_lettre_propre(&c).is_none() {
                return refuser(
                    "Le code de la lettre a douze lettres et chiffres, par groupes de quatre."
                        .into(),
                );
            }
            let tableau = en_classe.get_untracked().then(|| seance.get_untracked());
            if tableau
                .as_deref()
                .is_some_and(|t| code_six_chiffres(t).is_none())
            {
                return refuser("Le code du tableau a six chiffres.".into());
            }
            erreur.set(None);
            en_cours.set(true);
            let suite = suite.clone();
            spawn_local(async move {
                let b = SaisirLettre {
                    code: c,
                    seance: tableau,
                    etablissement_id: etab.get_value(),
                };
                suite(session::client().lettre_saisir(&b).await);
            });
        })
    };
    let confirmer = Callback::new(move |_: ()| {
        if en_cours.get_untracked() {
            return;
        }
        let c = confirmation.get_untracked();
        if code_six_chiffres(&c).is_none() {
            return refuser("Le code reçu a six chiffres.".into());
        }
        erreur.set(None);
        en_cours.set(true);
        let suite = suite.clone();
        spawn_local(async move {
            let b = ConfirmerLettre {
                code: code.get_untracked(),
                confirmation: c,
                etablissement_id: etab.get_value(),
            };
            suite(session::client().lettre_confirmer(&b).await);
        });
    });

    view! {
        <CadrePublic titre="Activer mon compte">
            {move || match envoye_a.get() {
                None => view! {
                    <p>"Vous avez reçu une lettre de l'établissement : recopiez le code imprimé."</p>
                    <form class="connexion__formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        demander.run(());
                    }>
                        <ChampTexte id="act-code" libelle="Code de la lettre" valeur=code requis=true autocomplete="off" placeholder="ABCD-EFGH-2345"/>
                        <Case id="act-classe" libelle="Je suis en classe, un code est écrit au tableau" coche=en_classe/>
                        {move || en_classe.get().then(|| view! {
                            <ChampTexte id="act-tableau" libelle="Code du tableau" valeur=seance requis=true inputmode="numeric" autocomplete="off"/>
                        })}
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>"Continuer"</Bouton>
                    </form>
                }.into_any(),
                Some(a) => view! {
                    <p>{format!("Un code à six chiffres vient de partir vers {a}. Il est valable dix minutes.")}</p>
                    <form class="connexion__formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                        ev.prevent_default();
                        confirmer.run(());
                    }>
                        <ChampTexte id="act-confirmation" libelle="Code reçu" valeur=confirmation requis=true inputmode="numeric" autocomplete="one-time-code"/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || en_cours.get())>"Valider"</Bouton>
                    </form>
                    <p class="mac-liens">
                        <Bouton variante=Variante::Discret on_click=demander>"Renvoyer un code"</Bouton>
                    </p>
                    <p class="connexion__aide">"Ce n'est plus votre numéro ni votre adresse ? Passez au secrétariat avec une pièce d'identité."</p>
                }.into_any(),
            }}
            <details class="connexion__aide">
                <summary>"Reconnaître un vrai message de l'établissement"</summary>
                <ul>
                    <li>"L'établissement ne demande jamais votre mot de passe ni un code, ni par message ni par téléphone."</li>
                    <li>"L'adresse du lien est celle que vous voyez en haut de cette page."</li>
                    <li>"Un message pressant, une menace ou une demande d'argent : ne cliquez pas, appelez l'établissement."</li>
                </ul>
            </details>
            <Annonce message=Signal::derive(move || annonce.get())/>
        </CadrePublic>
    }
}
