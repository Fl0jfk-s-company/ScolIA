//! Mentions légales et politique de confidentialité (pages publiques, sans compte) et leur réglage par la direction.
//! Rien n'est rédigé à la place de l'établissement : la page ne montre que ce qui a été saisi.

pub mod modele;
mod reglage;

pub use reglage::PageReglageMentions;

use ent_types::mentions::MentionsPubliquesDto;
use ent_web_ui::{Alerte, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::noyau::session;
use crate::{config_connexion, ParametresConnexion};
use modele::{lignes_editeur, lignes_hebergeur, paragraphes};

/// Adresse d'une page légale, en gardant l'établissement désigné.
pub fn avec_etab(chemin: &str, etab: Option<Uuid>) -> String {
    match etab {
        Some(id) => format!("{chemin}?etab={id}"),
        None => chemin.to_string(),
    }
}

/// Établissement désigné par le lien (`?etab=`), s'il y en a un.
fn etablissement_du_lien() -> Memo<Option<Uuid>> {
    let requete = use_query_map();
    Memo::new(move |_| {
        requete
            .with(|q| q.get("etab"))
            .and_then(|e| Uuid::parse_str(e.trim()).ok())
    })
}

fn chargement() -> LocalResource<Result<MentionsPubliquesDto, ent_web_api::ApiError>> {
    let du_lien = etablissement_du_lien();
    LocalResource::new(move || {
        let du_lien = du_lien.get();
        async move {
            // Le lien, sinon l'adresse du site ou la configuration du serveur désignent l'établissement.
            let etablissement = match du_lien {
                Some(id) => Some(id),
                None => config_connexion()
                    .await
                    .ok()
                    .and_then(|c: ParametresConnexion| c.etablissement_id),
            };
            session::client().mentions_publiques(etablissement).await
        }
    })
}

#[component]
fn CadreLegal(titre: &'static str, children: Children) -> impl IntoView {
    let etab = etablissement_du_lien();
    view! {
        <Title text=titre/>
        <main id="contenu" class="legal">
            <h1>{titre}</h1>
            {children()}
            <nav class="legal__liens" aria-label="Pages légales">
                <a href=move || avec_etab("/mentions-legales", etab.get())>"Mentions légales"</a>
                <a href=move || avec_etab("/confidentialite", etab.get())>"Confidentialité"</a>
                <a href="/web/connexion">"Connexion"</a>
            </nav>
        </main>
    }
}

fn liste(titre: &'static str, lignes: Vec<(&'static str, String)>) -> Option<impl IntoView> {
    (!lignes.is_empty()).then(|| {
        view! {
            <section>
                <h2>{titre}</h2>
                <dl class="legal__fiche">
                    {lignes.into_iter().map(|(l, v)| view! { <dt>{l}</dt><dd>{v}</dd> }).collect_view()}
                </dl>
            </section>
        }
    })
}

fn texte_libre(texte: Option<String>) -> impl IntoView {
    texte
        .map(|t| paragraphes(&t))
        .unwrap_or_default()
        .into_iter()
        .map(|p| view! { <p class="legal__texte">{p}</p> })
        .collect_view()
}

fn indisponible() -> impl IntoView {
    view! {
        <Alerte niveau=Niveau::Info titre="Ces informations ne sont pas disponibles à cette adresse.">
            <p>"Adressez-vous à votre établissement."</p>
        </Alerte>
    }
}

/// `/mentions-legales`.
#[component]
pub fn PageMentionsLegales() -> impl IntoView {
    let donnees = chargement();
    view! {
        <CadreLegal titre="Mentions légales">
            {move || match donnees.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement des mentions légales…"/> }.into_any(),
                Some(Err(_)) => indisponible().into_any(),
                Some(Ok(m)) => {
                    let editeur = lignes_editeur(&m);
                    let hebergeur = lignes_hebergeur(&m);
                    let complet = !editeur.is_empty() && !hebergeur.is_empty();
                    view! {
                        {(!complet).then(|| view! {
                            <Alerte niveau=Niveau::Info titre="L'établissement n'a pas encore complété toutes ses mentions légales."/>
                        })}
                        {liste("Éditeur du site", editeur)}
                        {liste("Hébergement", hebergeur)}
                        {texte_libre(m.complement_mentions)}
                    }.into_any()
                }
            }}
        </CadreLegal>
    }
}

/// `/confidentialite`.
#[component]
pub fn PageConfidentialite() -> impl IntoView {
    let donnees = chargement();
    view! {
        <CadreLegal titre="Protection des données">
            {move || match donnees.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement de la politique de confidentialité…"/> }.into_any(),
                Some(Err(_)) => indisponible().into_any(),
                Some(Ok(m)) => {
                    let responsable = modele::lignes(&[
                        ("Responsable du traitement", &m.editeur_nom),
                        ("Adresse", &m.adresse),
                        ("Courriel", &m.courriel),
                        ("Délégué à la protection des données", &m.dpo_contact),
                    ]);
                    let publiee = !m.rubriques.is_empty();
                    view! {
                        {liste("Qui est responsable de vos données", responsable)}
                        {(!publiee).then(|| view! {
                            <Alerte niveau=Niveau::Info titre="La notice détaillée de l'établissement n'est pas encore publiée.">
                                <p>"Vous pouvez la demander à l'établissement ou à son délégué à la protection des données."</p>
                            </Alerte>
                        })}
                        {m.rubriques.into_iter().map(|r| view! {
                            <section>
                                <h2>{r.titre}</h2>
                                <ul>{r.lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                            </section>
                        }).collect_view()}
                        {texte_libre(m.complement_confidentialite)}
                        <section>
                            <h2>"Exercer vos droits"</h2>
                            <p>
                                "Vous pouvez demander l'accès à vos données, leur rectification ou leur effacement, et introduire une réclamation auprès de la CNIL. "
                                <a href="/web/demande-droits">"Déposer une demande sans compte"</a>
                            </p>
                        </section>
                    }.into_any()
                }
            }}
        </CadreLegal>
    }
}
