//! Bouton de téléchargement de la fiche de secours du jour (ADM-91), affiché sur l'écran de remise. Le serveur juge
//! le droit et journalise la génération.

use ent_web_ui::{Alerte, Bouton, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::noyau::ecriture::message_echec;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn BoutonFicheSecours() -> impl IntoView {
    let en_cours = RwSignal::new(false);
    let retour = RwSignal::new(None::<Result<(), String>>);
    let produire = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        retour.set(None);
        spawn_local(async move {
            let r = session::client()
                .fiche_secours()
                .await
                .map_err(message_echec)
                .and_then(|o| {
                    enregistrer_telechargement("fiche-de-secours.pdf", "application/pdf", &o)
                });
            en_cours.set(false);
            retour.set(Some(r));
        });
    });
    view! {
        <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=produire>"Fiche de secours du jour (PDF)"</Bouton>
        {move || retour.get().map(|r| match r {
            Ok(()) => view! {
                <Alerte niveau=Niveau::Info titre="Fiche enregistrée : document confidentiel, à détruire ce soir."/>
            }.into_any(),
            Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
        })}
    }
}
