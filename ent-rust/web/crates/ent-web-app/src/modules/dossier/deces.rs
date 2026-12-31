//! Décès d'un responsable (ADM-04) : date, récapitulatif, puis compte rendu de ce qui reste à
//! faire. Aucun message n'est envoyé à la famille.

use ent_web_api::DecesPersonneBody;
use ent_web_ui::{use_notifications, Alerte, Bouton, ChampTexte, Dialogue, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub fn DialogueDeces(
    personne: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, personne);
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = Callback::new(move |_| {
        let Some((id, _)) = personne.get_untracked() else {
            return;
        };
        let Ok(date_deces) = date.get_untracked().parse::<chrono::NaiveDate>() else {
            return erreur.set(Some("Indiquez la date du décès.".into()));
        };
        spawn_local(async move {
            match session::client()
                .declarer_deces_personne(id, &DecesPersonneBody { date_deces })
                .await
            {
                Ok(r) => {
                    erreur.set(None);
                    date.set(String::new());
                    ouvert.set(false);
                    notifications.succes(format!(
                        "Décès enregistré : {} lien(s) clos, plus aucun message vers cette personne.",
                        r.liens_clos
                    ));
                    if !r.payeur_de.is_empty() {
                        notifications.info(format!(
                            "Elle payait pour {} élève(s) : désignez un autre payeur.",
                            r.payeur_de.len()
                        ));
                    }
                    if !r.sans_titulaire.is_empty() {
                        notifications.info(format!(
                            "{} élève(s) n'ont plus de titulaire de l'autorité parentale.",
                            r.sans_titulaire.len()
                        ));
                    }
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    view! {
        <Dialogue ouvert=ouvert titre="Signaler un décès" id="fiche-deces">
            <p>{move || personne.get().map(|(_, n)| format!("{n} : tous ses liens avec des élèves seront clos à cette date, et plus aucun message ne lui sera adressé. Rien n'est envoyé à la famille."))}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="deces-date" libelle="Date du décès" genre="date" valeur=date/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=enregistrer>"Enregistrer le décès"</Bouton>
            </div>
        </Dialogue>
    }
}
