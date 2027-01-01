//! La page d'un responsable **sans compte** : lien personnel, puis code reçu par courriel, en **lecture seule** (R-B27).
//! Aucun jeton n'est gardé hors de la mémoire de la page. Avant le code, rien ne désigne l'enfant.

use ent_types::orientation::{CodeLienBody, FicheDto, JetonLienBody, LienPublicDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_location;
use uuid::Uuid;

use super::fiche::{Calendrier, Decision, Historique, InformationDonnees};
use super::modele::{date_fr, libelle_etape, lire_lien};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageFicheLien() -> impl IntoView {
    let fragment = use_location().hash;
    let lien = RwSignal::new(None::<(Uuid, String)>);
    let presentation = RwSignal::new(None::<LienPublicDto>);
    let code = RwSignal::new(String::new());
    let code_envoye = RwSignal::new(false);
    let fiche = RwSignal::new(None::<FicheDto>);
    let erreur = RwSignal::new(None::<String>);
    let ouvrir = move || {
        let Some((id, jeton)) = lien.get_untracked() else {
            return;
        };
        let b = CodeLienBody {
            jeton,
            code: code.get_untracked().trim().to_string(),
        };
        leptos::task::spawn_local(async move {
            match session::client().fdo_lien_fiche(id, &b).await {
                Ok(f) => {
                    erreur.set(None);
                    fiche.set(Some(f));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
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
                .fdo_lien_consulter(id, &JetonLienBody { jeton })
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
                .fdo_lien_code(id, &JetonLienBody { jeton })
                .await?;
            code_envoye.set(true);
            Ok("Un code vient d'être envoyé à votre adresse.".to_string())
        });
    };
    view! {
        <Title text="Fiche de dialogue d'orientation"/>
        <EnTetePage
            titre="Fiche de dialogue d'orientation".to_string()
            sous_titre="Consultation par un responsable sans compte.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || presentation.get().map(|p| view! {
            <p>
                <strong>{p.etablissement}</strong> " · " {p.campagne} " · " {libelle_etape(&p.etape)}
                ". Lien valable jusqu'au " {date_fr(a_paris(p.expire_le).date())} "."
            </p>
        })}
        <p>
            "Ce lien sert seulement à lire. Pour répondre et signer en ligne, activez votre compte ENT auprès du secrétariat ; vous pouvez aussi lui remettre le formulaire papier signé."
        </p>
        {move || (presentation.get().is_some() && fiche.get().is_none()).then(|| view! {
            <section class="fgc-section">
                <p>"Demandez un code : il arrive à l'adresse à laquelle ce lien a été envoyé."</p>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander_code)>"Recevoir mon code"</Bouton>
                </div>
                {move || code_envoye.get().then(|| view! {
                    <ChampTexte id="fdo-code" libelle="Code à six chiffres" valeur=code requis=true/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvrir())>"Ouvrir la fiche"</Bouton>
                    </div>
                })}
            </section>
        })}
        {move || fiche.get().map(|f| view! {
            <section class="fgc-section" aria-labelledby="fdo-lien-titre">
                <h2 id="fdo-lien-titre" class="vs-section-titre">{f.eleve_nom.clone()}</h2>
                <p><strong>{f.prochaine_action.clone()}</strong></p>
                <Calendrier f=f.clone()/>
                <Historique f=f.clone()/>
                // Aucune action n'est ouverte par lien : la décision se lit sans bouton.
                {f.decision.is_some().then(|| view! { <Decision f=f.clone() ecriture=ecriture/> })}
                <InformationDonnees/>
            </section>
        })}
    }
}
