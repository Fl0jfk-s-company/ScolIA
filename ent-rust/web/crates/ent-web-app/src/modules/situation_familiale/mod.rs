//! **Situation familiale** d'un élève (`/web/eleves/{id}/famille`, socle 4, lots A3, A4, A5) : autorité
//! et fin des liens, interdictions, résidence alternée et exceptions. Le serveur décide de tout (droits,
//! pièce exigée, effets) ; chaque geste sensible dit ses effets avant d'être confirmé.

mod interdictions;
mod liens;
mod membres;
pub mod modele;
mod residence;

/// `(identifiant, libellé)` des foyers des responsables d'un élève.
pub(crate) fn foyers_des_responsables(
    responsables: &[ent_types::dossier::ResponsableDto],
) -> Vec<(String, String)> {
    residence::foyers(responsables)
}

use ent_web_api::ApiError;
use ent_web_ui::{EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageSituationFamiliale() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let version = RwSignal::new(0u32);
    let fiche = LocalResource::new(move || {
        let id = id.get();
        let _ = version.get();
        async move {
            match id {
                Some(id) => session::client().fiche_dossier(id).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    let recharger = Callback::new(move |_| version.update(|v| *v += 1));
    let moteur = use_droits_moteur();
    view! {
        <Title text="Situation familiale"/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Dossier inaccessible" message="Cet élève n'existe pas ou son dossier ne vous est pas ouvert."/>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
            }.into_any(),
            Some(Ok(f)) => {
                let eleve = f.eleve_id;
                let titre = format!("{} {}", f.prenom, f.nom.to_uppercase());
                let responsables = StoredValue::new(f.responsables.clone());
                let contacts = f.contacts.clone();
                let interdictions = f.interdictions.clone();
                view! {
                    <p><a href=format!("/web/eleves/{eleve}/dossier")>"Retour au dossier"</a></p>
                    <EnTetePage titre=titre surtitre="Situation familiale".to_string()/>
                    <Show when=move || moteur.with(|d| d.a("personnes.gerer"))>
                        <p><a href=format!("/web/eleves/{eleve}/famille/separation")>"Séparer un foyer…"</a></p>
                    </Show>
                    <liens::Liens responsables=responsables.get_value() recharger=recharger/>
                    <interdictions::Interdictions eleve=eleve responsables=responsables.get_value()
                        contacts=contacts liste=interdictions recharger=recharger/>
                    <Show when=move || moteur.with(|d| d.a("responsables.lire") || d.a("personnes.gerer"))>
                        <residence::Residence eleve=eleve responsables=responsables.get_value() recharger=recharger/>
                    </Show>
                }.into_any()
            }
        }}
    }
}
