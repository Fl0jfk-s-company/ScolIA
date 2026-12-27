//! Codes de secours (socle 1, lot A8) : dix codes à usage unique pour se connecter sans sa passkey.
//! Ils ne s'affichent qu'une fois, à leur création.

use ent_web_api::{ApiError, EtatCodesSecours};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::modele::{message_action_sensible, phrase_codes, texte_codes};
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session::{self, use_session};
use crate::noyau::telechargement::enregistrer_telechargement;

/// Proposés seulement à qui a une passkey : sans elle, le mot de passe suffit déjà pour se connecter.
#[component]
pub fn SectionCodesSecours(annonce: RwSignal<String>) -> impl IntoView {
    let ctx = use_session();
    let utile = Memo::new(move |_| ctx.securite.get().is_some_and(|m| m.passkey_count > 0));
    view! { {move || utile.get().then(|| view! { <Codes annonce=annonce/> })} }
}

#[component]
fn Codes(annonce: RwSignal<String>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let etat = LocalResource::new(move || {
        version.track();
        async { session::client().codes_secours_etat().await }
    });
    let confirmation = RwSignal::new(String::new());
    let codes = RwSignal::new(Vec::<String>::new());
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        if confirmation.get_untracked().is_empty() {
            erreur.set(Some(
                "Saisissez votre mot de passe actuel, ou confirmez avec votre passkey.".into(),
            ));
            return;
        }
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client()
                .codes_secours_creer(&confirmation.get_untracked())
                .await;
            en_cours.set(false);
            match r {
                Ok(l) => {
                    confirmation.set(String::new());
                    codes.set(l);
                    annonce.set("Codes de secours créés. Notez-les maintenant.".into());
                    version.update(|v| *v += 1);
                }
                Err(e) => {
                    let m = match &e {
                        ApiError::Conflit(_) => e.message_utilisateur(),
                        _ => message_action_sensible(&e),
                    };
                    annonce.set(m.clone());
                    erreur.set(Some(m));
                }
            }
        });
    };
    view! {
        <section class="securite__bloc" aria-labelledby="securite-codes-titre">
            <h2 id="securite-codes-titre" class="securite__titre">"Codes de secours"</h2>
            <p class="securite__aide">
                "Si vous perdez votre téléphone ou votre clé, un code remplace votre passkey une seule fois. Gardez-les hors de cet appareil, sur papier par exemple."
            </p>
            {move || match etat.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des codes de secours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(EtatCodesSecours { restants, .. })) => view! { <p>{phrase_codes(restants)}</p> }.into_any(),
            }}
            {move || {
                let l = codes.get();
                (!l.is_empty())
                    .then(|| {
                        let texte = texte_codes(&l);
                        view! {
                            <Alerte niveau=Niveau::Avertissement titre="Notez ces codes maintenant : ils ne seront plus affichés.">
                                <ul class="securite__codes">
                                    {l.into_iter().map(|c| view! { <li><code>{c}</code></li> }).collect_view()}
                                </ul>
                                <div class="ui-dialogue__actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                        if let Err(m) = enregistrer_telechargement("codes-de-secours.txt", "text/plain", texte.as_bytes()) {
                                            erreur.set(Some(m));
                                        }
                                    })>"Télécharger"</Bouton>
                                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| codes.set(Vec::new()))>
                                        "Je les ai notés"
                                    </Bouton>
                                </div>
                            </Alerte>
                        }
                    })
            }}
            <form class="securite__formulaire" on:submit=creer novalidate>
                <ChampTexte id="codes-mdp" libelle="Mot de passe actuel" valeur=confirmation genre="password" requis=true
                    autocomplete="current-password" aide="Créer de nouveaux codes annule les précédents."/>
                <ConfirmerParPasskey champ=confirmation/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div>
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=en_cours>"Créer mes codes de secours"</Bouton>
                </div>
            </form>
        </section>
    }
}
