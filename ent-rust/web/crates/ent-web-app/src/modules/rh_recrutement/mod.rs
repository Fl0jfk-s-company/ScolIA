//! Recrutement, DPAE et registre unique du personnel (socle 49, lot RH2c) : `/web/rh/recrutement`. Les postes à pourvoir,
//! les contrats dont la DPAE n'est pas attestée et le registre unique, dérivé des contrats. Aucun NIR ni IBAN ici.
//! Candidatures, attestation de DPAE, titres de séjour et lien d'embauche. Le serveur reste l'autorité
//! (droits `rh.recruter` et `rh.dossier.gerer`).

mod candidats;
mod dossiers;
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
        {move || {
            let m = moteur.get();
            let (recruter, gerer) = (m.peut_recruter_rh(), m.peut_gerer_dossiers_rh());
            if droits.get().personnel && (recruter || gerer) {
                view! {
                    {recruter.then(|| view! { <Contenu/> })}
                    {gerer.then(|| view! { <dossiers::Dossiers/> })}
                }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui gère le recrutement ou les dossiers du personnel."/> }.into_any()
            }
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
                                <details>
                                    <summary>"Candidatures"</summary>
                                    <candidats::Candidats poste=p.id ouvert=p.ferme_le.is_none() on_ferme=Callback::new(move |_| version.update(|v| *v += 1))/>
                                </details>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
            let n = session::client().rh_candidats_purger().await?;
            Ok(format!("{n} candidature(s) échue(s) effacée(s)."))
        }))>"Effacer les candidatures échues"</Bouton>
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
