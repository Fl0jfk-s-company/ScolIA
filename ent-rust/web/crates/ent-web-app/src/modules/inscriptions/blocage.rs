//! Bloquer ou débloquer un dossier, annuler une validation récente (socle 3, INS-I0).

use ent_web_api::types_inscriptions::{AnnulationValidationBody, BlocageBody};
use ent_web_ui::{use_notifications, Alerte, Bouton, ChampTexte, Dialogue, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_echec;
use crate::noyau::session;

#[derive(Clone, Copy)]
enum Geste {
    Bloquer,
    Debloquer,
    AnnulerValidation,
}

#[component]
pub fn PanneauBlocage(
    dossier_id: Uuid,
    bloquer: bool,
    debloquer: bool,
    annuler: bool,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let geste = RwSignal::new(Geste::Bloquer);
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvrir = move |g: Geste| {
        Callback::new(move |_| {
            geste.set(g);
            motif.set(String::new());
            erreur.set(None);
            ouvert.set(true);
        })
    };
    let appliquer = Callback::new(move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            return erreur.set(Some("Indiquez le motif.".into()));
        }
        let g = geste.get_untracked();
        spawn_local(async move {
            let client = session::client();
            let r = match g {
                Geste::AnnulerValidation => client
                    .annuler_validation_dossier(dossier_id, &AnnulationValidationBody { motif: m })
                    .await
                    .map(|r| {
                        format!(
                            "Validation annulée : {} invitation(s) et {} lien(s) retirés.",
                            r.invitations_revoquees, r.liens_suspendus
                        )
                    }),
                _ => client
                    .bloquer_dossier(
                        dossier_id,
                        &BlocageBody {
                            bloquer: matches!(g, Geste::Bloquer),
                            motif: m,
                        },
                    )
                    .await
                    .map(|_| "Dossier mis à jour.".to_string()),
            };
            match r {
                Ok(message) => {
                    ouvert.set(false);
                    notifications.succes(message);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    view! {
        <div class="barre-actions">
            {bloquer.then(|| view! { <Bouton variante=Variante::Discret on_click=ouvrir(Geste::Bloquer)>"Bloquer (désaccord)"</Bouton> })}
            {debloquer.then(|| view! { <Bouton variante=Variante::Secondaire on_click=ouvrir(Geste::Debloquer)>"Lever le blocage"</Bouton> })}
            {annuler.then(|| view! { <Bouton variante=Variante::Discret on_click=ouvrir(Geste::AnnulerValidation)>"Annuler la validation"</Bouton> })}
        </div>
        <Dialogue ouvert=ouvert titre="Confirmer" id="ins-blocage">
            <p>{move || match geste.get() {
                Geste::Bloquer => "Le dossier ne pourra plus recevoir de décision tant que le blocage n'est pas levé.",
                Geste::Debloquer => "Le dossier reprend là où il était. Un désaccord déclaré par un responsable se lève avec une pièce, pas ici.",
                Geste::AnnulerValidation => "La fiche créée est archivée, les invitations sont révoquées et la facture annulée. Possible seulement peu après la validation, et si rien n'a été produit depuis.",
            }}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="ins-blocage-motif" libelle="Motif" valeur=motif/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=appliquer>"Confirmer"</Bouton>
            </div>
        </Dialogue>
    }
}
