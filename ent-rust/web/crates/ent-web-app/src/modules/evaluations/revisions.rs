//! Demandes de révision de note (socle 21, V7, EVA-166, CE-59) : `/web/evaluations/revisions`.
//!
//! La famille ou l'élève demande ; le professeur du cours (ou la direction) répond. La réponse **ne change pas la
//! note** : une correction passe par la grille, ou par la direction après l'arrêt. Les droits et les états sont ceux
//! du serveur ; l'écran ne nomme pas quel parent a demandé, seulement son rôle.

use ent_types::evaluations_v7::{RepondreRevisionBody, RevisionPersonnelDto};
use ent_web_ui::{
    Badge, Bouton, Case, EnTetePage, EtatVide, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageRevisions() -> impl IntoView {
    let toutes = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let t = toutes.get();
        let _ = version.get();
        async move { session::client().eva7_revisions_personnel(t).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Demandes de révision"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Demandes de révision".to_string()
            sous_titre="Une famille ou un élève demande à revoir une note. Votre réponse leur est transmise ; elle ne change pas la note.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Case id="rev-toutes".to_string() libelle="Voir aussi les demandes closes".to_string() coche=toutes/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des demandes de révision…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune demande" message="Aucune demande de révision à traiter."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|d| view! { <LigneRevision d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneRevision(d: RevisionPersonnelDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let ouverte = d.etat == "ouverte";
    let reponse = RwSignal::new(String::new());
    let envoyer = move |_| {
        let texte = reponse.get().trim().to_string();
        if texte.is_empty() {
            ecriture
                .erreur
                .set(Some("Écrivez une réponse.".to_string()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .eva7_repondre_revision(id, &RepondreRevisionBody { reponse: texte })
                .await
                .map(|_| "Réponse envoyée.".to_string())
        });
    };
    let (libelle, ton) = match d.etat.as_str() {
        "ouverte" => ("À traiter", TonEtat::Avertissement),
        "repondue" => ("Répondue", TonEtat::Ok),
        _ => ("Retirée", TonEtat::Neutre),
    };
    let demandeur = match d.demandeur_role.as_deref() {
        Some("eleve") => "par l'élève",
        Some("parent") => "par la famille",
        _ => "",
    };
    view! {
        <li class="dis-personne">
            <p>
                <Badge libelle=libelle.to_string() ton=ton/>
                <strong>{format!(" {} {}", d.eleve_prenom, d.eleve_nom)}</strong>
                {format!(" · {} · demandée {demandeur} le {}", d.evaluation_titre, date_heure_paris(d.cree_le))}
            </p>
            <p class="dis-recit">{d.message.clone()}</p>
            {d.reponse.clone().map(|r| view! { <p><strong>"Réponse : "</strong>{r}</p> })}
            {ouverte.then(|| view! {
                <ZoneTexte id=format!("rev-reponse-{id}") libelle="Votre réponse".to_string() valeur=reponse/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Répondre"</Bouton>
                </div>
            })}
        </li>
    }
}
