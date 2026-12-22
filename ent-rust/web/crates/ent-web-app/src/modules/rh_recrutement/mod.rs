//! Recrutement, DPAE et registre unique du personnel (socle 49, lot RH2c) : `/web/rh/recrutement`. Les postes à pourvoir,
//! les contrats dont la DPAE n'est pas attestée et le registre unique, dérivé des contrats. Aucun NIR ni IBAN ici.
//! Le serveur reste l'autorité (droit `rh.recruter`).

pub mod modele;

use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    libelle_type_contrat, phrase_poste, phrase_quotite, phrase_sortie, quotite_depuis_pourcentage,
};

#[component]
pub fn PageRecrutement() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Recrutement RH"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Recrutement et registre du personnel".to_string()
            sous_titre="Postes à pourvoir, déclarations préalables à l'embauche attendues, registre unique du personnel.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_recruter_rh() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui gère le recrutement."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let postes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_postes().await }
    });
    let dpae = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_dpae_manquantes(aujourdhui()).await }
    });
    let salaries = LocalResource::new(move || async move {
        session::client().rh_salaries().await.unwrap_or_default()
    });
    let registre = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_registre_unique(aujourdhui()).await }
    });
    let intitule = RwSignal::new(String::new());
    let quotite = RwSignal::new("100".to_string());
    let ouvrir = Callback::new(move |_| {
        let (i, q) = (intitule.get_untracked(), quotite.get_untracked());
        ecriture.lancer(async move {
            let bps = quotite_depuis_pourcentage(&q).ok_or_else(|| {
                ent_web_api::ApiError::Invalide(
                    "La quotité est un pourcentage entre 1 et 100.".to_string(),
                )
            })?;
            session::client()
                .rh_poste_ouvrir(i.trim(), "cdd", bps, aujourdhui())
                .await?;
            intitule.set(String::new());
            Ok("Poste ouvert.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="rr-postes">
            <h2 id="rr-postes" class="vs-section-titre">"Postes à pourvoir"</h2>
            <div class="rhe-actions">
                <ChampTexte id="rr-intitule" libelle="Intitulé du poste" valeur=intitule requis=true/>
                <ChampTexte id="rr-quotite" libelle="Quotité (%)" valeur=quotite requis=true/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir>"Ouvrir le poste (CDD)"</Bouton>
            </div>
            {move || match postes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des postes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| postes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun poste" message="Ouvrez un poste pour recevoir des candidatures."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="rhe-ligne">
                                <strong>{p.intitule.clone()}</strong>
                                <span>{libelle_type_contrat(&p.type_contrat)}</span>
                                <span>{phrase_quotite(p.quotite_bps)}</span>
                                <span class="texte-attenue">{phrase_poste(p.ouvert_le, p.ferme_le)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rr-dpae">
            <h2 id="rr-dpae" class="vs-section-titre">"DPAE à attester"</h2>
            {move || match dpae.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des DPAE…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dpae.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est attesté" message="Chaque contrat en cours a son accusé de déclaration préalable."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|d| view! {
                            <li class="rhe-ligne">
                                <strong>"Contrat sans accusé"</strong>
                                <span>{move || salaries.get().and_then(|s| s.iter().find(|x| x.id == d.salarie_id).map(|x| format!("Matricule {}", x.matricule)))}</span>
                                <span class="texte-attenue">{format!("Début le {}", d.du.format("%d/%m/%Y"))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rr-registre">
            <h2 id="rr-registre" class="vs-section-titre">"Registre unique du personnel"</h2>
            {move || match registre.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Registre vide" message="Aucun contrat enregistré."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|r| view! {
                            <li class="rhe-ligne">
                                <strong>{format!("{} {}", r.prenom.clone().unwrap_or_default(), r.nom)}</strong>
                                <span>{r.matricule.clone()}</span>
                                <span>{libelle_type_contrat(&r.type_contrat)}</span>
                                <span class="texte-attenue">{format!("Entré le {}", r.entree_le.format("%d/%m/%Y"))}</span>
                                <span class="texte-attenue">{phrase_sortie(r.sortie_le)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
