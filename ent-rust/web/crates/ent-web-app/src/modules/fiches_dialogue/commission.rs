//! Page d'un membre de la commission d'appel **sans compte** (R-B33) : lien nominatif puis code reçu par courriel ; il ne
//! fait que télécharger le dossier, filigrané à son nom. Avant le code, rien ne désigne l'élève.

use ent_types::orientation::{CodeLienBody, CommissionPublicDto, JetonLienBody};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_location;
use uuid::Uuid;

use super::modele::{date_fr, lire_lien};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn PageCommissionAppel() -> impl IntoView {
    let fragment = use_location().hash;
    let lien = RwSignal::new(None::<(Uuid, String)>);
    let presentation = RwSignal::new(None::<CommissionPublicDto>);
    let code = RwSignal::new(String::new());
    let code_envoye = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    // Le fragment n'existe que dans le navigateur : il se lit après l'hydratation.
    Effect::new(move |_| {
        let Some((id, jeton)) = lire_lien(&fragment.get()) else {
            erreur.set(Some(
                "Ce lien est incomplet. Ouvrez-le depuis le message reçu.".into(),
            ));
            return;
        };
        lien.set(Some((id, jeton.clone())));
        leptos::task::spawn_local(async move {
            match session::client()
                .fdo_commission_consulter(id, &JetonLienBody { jeton })
                .await
            {
                Ok(p) => {
                    erreur.set(None);
                    presentation.set(Some(p));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    let demander_code = move |_| {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .fdo_commission_code(id, &JetonLienBody { jeton })
                .await?;
            code_envoye.set(true);
            Ok("Un code vient d'être envoyé à votre adresse.".to_string())
        });
    };
    let telecharger = move |_| {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        let b = CodeLienBody {
            jeton,
            code: code.get_untracked().trim().to_string(),
        };
        leptos::task::spawn_local(async move {
            match session::client().fdo_commission_dossier(id, &b).await {
                Ok(octets) => {
                    erreur.set(
                        enregistrer_telechargement(
                            "dossier-commission.pdf",
                            "application/pdf",
                            &octets,
                        )
                        .err(),
                    );
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <Title text="Commission d'appel"/>
        <EnTetePage titre="Dossier de la commission d'appel".to_string() sous_titre="Lien personnel, sans compte.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || presentation.get().map(|p| view! {
            <p><strong>{p.etablissement}</strong></p>
            <p>{format!("Séance du {}. Accès ouvert jusqu'au {}.", date_fr(p.commission_le), date_fr(p.jusqu_au))}</p>
            <p>"Ce dossier est confidentiel. Le document téléchargé porte votre nom."</p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander_code)>"Recevoir un code"</Bouton>
            </div>
            {move || code_envoye.get().then(|| view! {
                <ChampTexte id="fdo-com-code" libelle="Code reçu par courriel" valeur=code/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(telecharger)>"Télécharger le dossier (PDF)"</Bouton>
                </div>
            })}
        })}
    }
}
