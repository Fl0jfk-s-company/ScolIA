//! Demandes d'explication sur les bulletins (socle 23, BUL-260), côté personnel : les demandes ouvertes des élèves dont
//! on lit les notes, avec réponse. Le serveur ne rend que ce que le personnel peut lire et refuse une seconde réponse.

use ent_types::evaluations::ReponseDemandeDto;
use ent_web_ui::{Bouton, EnTetePage, EtatVide, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::libelle_cible_demande;
use super::RACINE;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageDemandesBulletins() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().demandes_a_traiter().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Demandes d'explication sur les bulletins"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Demandes d'explication".to_string()
            sous_titre="Les questions des familles et des élèves sur un bulletin publié.".to_string()
        />
        <p class="eva-periode"><a href=RACINE>"Toutes les évaluations"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande d'explication à traiter."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|d| view! { <LigneDemande d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneDemande(
    d: ent_types::evaluations::DemandeATraiterDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let id: Uuid = d.demande.id;
    let reponse = RwSignal::new(String::new());
    let erreur: RwSignal<Option<String>> = RwSignal::new(None);
    let envoyer = Callback::new(move |_| {
        let texte = reponse.get_untracked();
        if texte.trim().is_empty() {
            erreur.set(Some("Écrivez la réponse.".to_string()));
            return;
        }
        if texte.trim().chars().count() > 1500 {
            erreur.set(Some(
                "La réponse est limitée à 1500 caractères.".to_string(),
            ));
            return;
        }
        erreur.set(None);
        let saisie = ReponseDemandeDto { reponse: texte };
        ecriture.lancer(async move {
            session::client().repondre_demande(id, &saisie).await?;
            Ok("Réponse envoyée.".to_string())
        });
    });
    let titre = format!("{} {}", d.eleve_prenom, d.eleve_nom);
    let objet = libelle_cible_demande(&d.demande.cible).to_string();
    let matiere = d
        .demande
        .matiere
        .clone()
        .map(|m| format!(" ({m})"))
        .unwrap_or_default();
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{titre}</strong>
                <p>{format!("{objet}{matiere} : {}", d.demande.message)}</p>
                <ZoneTexte id=format!("rep-{id}") libelle="Votre réponse" valeur=reponse requis=true
                    erreur=Signal::derive(move || erreur.get())/>
                <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Répondre"</Bouton>
            </div>
        </li>
    }
}
