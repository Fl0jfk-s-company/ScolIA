//! ET8 : « Joindre depuis mes documents ». On choisit des documents par leur nom ; l'écran qui l'utilise les joint une fois
//! son propre objet enregistré (travail, brouillon de remise, message).

use ent_web_api::ResultatRecherche;
use ent_web_ui::{Bouton, ChampTexte, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

#[component]
pub fn ChoisirDocuments(
    /// Préfixe des identifiants de champ, unique dans la page.
    #[prop(into)]
    id: String,
    choisis: RwSignal<Vec<(Uuid, String)>>,
) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<ResultatRecherche>::new());
    let message = RwSignal::new(None::<String>);
    let chercher = move || {
        let q = saisie.get_untracked();
        spawn_local(async move {
            match session::client().espaces_rechercher(q.trim()).await {
                Ok(l) => {
                    let l: Vec<_> = l.into_iter().filter(|r| !r.dossier).collect();
                    message.set(l.is_empty().then(|| "Aucun document à ce nom.".to_string()));
                    trouves.set(l);
                }
                Err(e) => message.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <ul class="documents__lignes" aria-label="Documents à joindre">
            {move || choisis.get().into_iter().map(|(element, nom)| view! {
                <li>
                    {nom}" "
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| choisis.update(|l| l.retain(|(e, _)| *e != element)))>"Retirer"</Bouton>
                </li>
            }).collect_view()}
        </ul>
        <details>
            <summary>"Joindre depuis mes documents"</summary>
            // « Entrée » dans ce champ cherche, sans envoyer le formulaire qui l'entoure.
            <div class="documents__outils" on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); chercher(); }>
                <ChampTexte id=format!("{id}-recherche") libelle="Nom du document" valeur=saisie genre="search"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| chercher())>"Chercher"</Bouton>
            </div>
            {move || message.get().map(|m| view! { <p role="status">{m}</p> })}
            <ul class="documents__lignes">
                {move || trouves.get().into_iter().map(|r| {
                    let element = r.id;
                    let nom = StoredValue::new(r.nom.clone());
                    view! {
                        <li>
                            {r.nom}<span class="documents__note">{r.espace_libelle}</span>
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| choisis.update(|l| {
                                if !l.iter().any(|(e, _)| *e == element) {
                                    l.push((element, nom.get_value()));
                                }
                            }))>"Choisir"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </details>
    }
}

/// Joint les documents choisis à une destination déjà enregistrée ; rend le premier refus, les autres sont joints.
pub async fn joindre_choisis(
    choisis: Vec<(Uuid, String)>,
    vers: &str,
    cible: Uuid,
) -> Result<(), String> {
    let mut refus = None;
    for (element, nom) in choisis {
        if let Err(e) = session::client()
            .espaces_joindre(element, vers, cible)
            .await
        {
            refus.get_or_insert(format!(
                "« {nom} » n'a pas pu être joint : {}",
                message_echec(e)
            ));
        }
    }
    refus.map_or(Ok(()), Err)
}
