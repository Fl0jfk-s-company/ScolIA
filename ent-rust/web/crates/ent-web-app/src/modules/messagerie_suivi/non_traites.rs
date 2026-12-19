//! Messages des familles sans réponse (`/web/messages/non-traites`, MSG-329) : la file du personnel de la
//! messagerie, du plus ancien au plus récent. L'ancienneté se dit en mots ; ouvrir une ligne ouvre la
//! conversation, où l'on répond.

use ent_web_api::FilNonTraite;
use ent_web_ui::{Annonce, Badge, EnTetePage, EtatVide, LienBouton, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    est_ancien, jours_attente, libelle_attente, resume_non_traites, LIMITE_NON_TRAITES,
};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageNonTraites() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        session::client()
            .messages_non_traites(LIMITE_NON_TRAITES)
            .await
    });
    let annonce = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(l)) = liste.get() {
            annonce.set(resume_non_traites(l.len()));
        }
    });
    view! {
        <Title text="Messages sans réponse"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Messages sans réponse".to_string()
            sous_titre="Les familles attendent une réponse : les plus anciens messages sont en tête.".to_string()
        >
            <LienBouton href="/web/messages">"Toutes les conversations"</LienBouton>
        </EnTetePage>
        <Annonce message=annonce/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des messages…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }
                    .into_any()
            }
            Some(Ok(l)) if l.is_empty() => {
                view! {
                    <EtatVide
                        titre=resume_non_traites(0)
                        message="Toutes les familles ont reçu une réponse.".to_string()
                    />
                }
                    .into_any()
            }
            Some(Ok(l)) => view! { <ListeNonTraites lignes=l/> }.into_any(),
        }}
    }
}

#[component]
fn ListeNonTraites(lignes: Vec<FilNonTraite>) -> impl IntoView {
    let jour = aujourdhui();
    view! {
        <p class="msg-suivi-compteur">{resume_non_traites(lignes.len())}</p>
        <ul class="msg-suivi-liste">
            {lignes
                .into_iter()
                .map(|l| {
                    let jours = chrono::DateTime::parse_from_rfc3339(&l.en_attente_depuis)
                        .ok()
                        .map(|d| jours_attente(d.with_timezone(&chrono::Utc), jour));
                    let href = format!("/web/messages/{}", l.fil.id);
                    let eleve = l.fil.eleve_label.clone().filter(|e| !e.trim().is_empty());
                    view! {
                        <li class="msg-suivi-ligne">
                            <a class="msg-suivi-sujet" href=href>{l.fil.sujet.clone()}</a>
                            {eleve.map(|e| view! { <span class="msg-suivi-eleve">{e}</span> })}
                            {jours
                                .map(|j| {
                                    let ton = if est_ancien(j) { TonEtat::Avertissement } else { TonEtat::Neutre };
                                    view! { <Badge libelle=libelle_attente(j) ton=ton/> }
                                })}
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}
