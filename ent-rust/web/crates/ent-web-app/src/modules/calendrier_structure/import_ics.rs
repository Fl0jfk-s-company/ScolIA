//! Reprise du calendrier scolaire officiel depuis le fichier `.ics` du ministère : aperçu, puis confirmation.

use ent_web_api::RapportImportIcs;
use ent_web_ui::{Alerte, Bouton, Niveau, Variante};
use leptos::html;
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

/// Lit le texte du fichier choisi. Hors navigateur : rien.
#[cfg(target_arch = "wasm32")]
async fn lire_texte(input: &web_sys::HtmlInputElement) -> Result<Option<String>, String> {
    let Some(fichier) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if fichier.size() > 512.0 * 1024.0 {
        return Err("Ce fichier est trop volumineux pour un calendrier.".into());
    }
    let valeur = wasm_bindgen_futures::JsFuture::from(fichier.text())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    valeur
        .as_string()
        .map(Some)
        .ok_or_else(|| "Ce fichier n'est pas un texte.".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_texte(_input: &web_sys::HtmlInputElement) -> Result<Option<String>, String> {
    Ok(None)
}

fn libelle_etat(e: &str) -> &'static str {
    match e {
        "ajoutee" => "à ajouter",
        "deja_la" => "déjà au calendrier",
        _ => "hors de l'année",
    }
}

#[component]
pub(super) fn ImportIcs(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let fichier = NodeRef::<html::Input>::new();
    let apercu = RwSignal::new(None::<(Uuid, String, RapportImportIcs)>);
    let erreur = RwSignal::new(None::<String>);
    let lire = move |_| {
        let Ok(id) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        let Some(input) = fichier.get_untracked() else {
            return;
        };
        erreur.set(None);
        apercu.set(None);
        leptos::task::spawn_local(async move {
            match lire_texte(&input).await {
                Ok(Some(texte)) => match session::client()
                    .importer_calendrier_ics(id, &texte, true)
                    .await
                {
                    Ok(r) => apercu.set(Some((id, texte, r))),
                    Err(e) => erreur.set(Some(e.to_string())),
                },
                Ok(None) => erreur.set(Some("Choisissez d'abord le fichier .ics.".to_string())),
                Err(m) => erreur.set(Some(m)),
            }
        });
    };
    view! {
        <details class="ra-section">
            <summary>"Reprendre le calendrier officiel depuis le fichier du ministère (.ics)"</summary>
            <p>
                "Téléchargez le calendrier de votre zone sur data.education.gouv.fr, puis déposez le fichier ici. "
                "Rien n'est écrit avant votre confirmation."
            </p>
            <label for="cal-ics">"Fichier .ics"</label>
            <input id="cal-ics" type="file" accept=".ics,text/calendar" node_ref=fichier/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(lire)>"Voir ce qui sera ajouté"</Bouton>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || apercu.get().map(|(id, texte, r)| {
                let a_ajouter = r.ajoutees;
                view! {
                    <ul>
                        {r.lignes.into_iter().map(|l| view! {
                            <li>{format!(
                                "{} : du {} au {} ({})",
                                l.libelle,
                                date_complete(l.du),
                                date_complete(l.au),
                                libelle_etat(&l.etat),
                            )}</li>
                        }).collect_view()}
                    </ul>
                    {(a_ajouter > 0).then(|| view! {
                        <Bouton on_click=Callback::new(move |_| {
                            let t = texte.clone();
                            apercu.set(None);
                            ecriture.lancer(async move {
                                let r = session::client().importer_calendrier_ics(id, &t, false).await?;
                                Ok(format!("{} période(s) ajoutée(s) au calendrier.", r.ajoutees))
                            });
                        })>{format!("Ajouter les {a_ajouter} période(s)")}</Bouton>
                    })}
                }
            })}
        </details>
    }
}
