//! Page sans compte d'un lien nominatif d'orientation : confirmer sa venue (intervenant) ou répondre au questionnaire de
//! devenir (ancien élève). Le jeton reste dans le fragment et en mémoire ; la page ne montre rien de personnel.

use ent_web_api::LienExterneOri;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_location;
use uuid::Uuid;

use super::modele::{lire_lien_ori, plage_fr};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn PageOrientationLien() -> impl IntoView {
    let fragment = use_location().hash;
    let lien = RwSignal::new(None::<(Uuid, String)>);
    let vue = RwSignal::new(None::<LienExterneOri>);
    let erreur = RwSignal::new(None::<String>);
    let repondu = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let situation = RwSignal::new("etudes_superieures".to_string());
    let formation = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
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
            match session::client().ori_lien_externe(id, &jeton).await {
                Ok(v) => {
                    erreur.set(None);
                    vue.set(Some(v));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let venue = move |vient: bool| {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().ori_lien_venue(id, &jeton, vient).await?;
            Ok("Merci, votre réponse est enregistrée.".to_string())
        });
    };
    let situations: Vec<(String, String)> = [
        ("etudes_superieures", "Études supérieures"),
        ("lycee", "Lycée"),
        ("apprentissage", "Apprentissage"),
        ("emploi", "Emploi"),
        ("service_civique", "Service civique"),
        ("recherche", "En recherche"),
        ("autre", "Autre"),
    ]
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .to_vec();
    view! {
        <Title text="Orientation"/>
        <EnTetePage titre="Votre réponse".to_string() sous_titre="Lien personnel, sans compte.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || vue.get().map(|v| {
            let situations = situations.clone();
            view! {
                <p><strong>{v.etablissement.clone()}</strong></p>
                {if v.nature == "intervenant" {
                    view! {
                        <p>{v.titre.clone()}</p>
                        {v.debut.map(|d| view! { <p>{plage_fr(d, d)}</p> })}
                        {v.lieu.clone().map(|l| view! { <p>{l}</p> })}
                        {v.effectif.filter(|n| *n > 0).map(|n| view! { <p>{format!("{n} élève(s) attendu(s).")}</p> })}
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| venue(true))>"Je confirme ma venue"</Bouton>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| venue(false))>"Je ne pourrai pas venir"</Bouton>
                        </div>
                    }.into_any()
                } else {
                    view! {
                        <p>"Que faites-vous cette année ? La réponse est facultative."</p>
                        {move || (!repondu.get()).then(|| view! {
                            <Selection id="ori-lien-situation" libelle="Situation" valeur=situation options=situations.clone()/>
                            <ChampTexte id="ori-lien-formation" libelle="Formation ou emploi (facultatif)" valeur=formation/>
                            <ChampTexte id="ori-lien-uai" libelle="Code UAI de l'établissement (facultatif)" valeur=uai/>
                            <div class="fgc-actions">
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let Some((id, jeton)) = lien.get_untracked() else { return };
                                    let (s, f, u) = (situation.get_untracked(), formation.get_untracked(), uai.get_untracked().trim().to_uppercase());
                                    ecriture.lancer(async move {
                                        session::client().ori_lien_devenir(id, &jeton, &s, &f, &u).await?;
                                        repondu.set(true);
                                        Ok("Merci, votre réponse est enregistrée.".to_string())
                                    });
                                })>"Envoyer"</Bouton>
                            </div>
                        })}
                    }.into_any()
                }}
            }
        })}
    }
}
