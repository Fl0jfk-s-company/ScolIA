//! Commande publique (socle 48, lot CG12) : compteur par famille d'achat, export des engagements pour Op@le, attestation de service
//! fait. Le compteur alerte, il ne bloque jamais (R-CG32).

use ent_types::comptabilite::{CompteurCommandeDto, FamilleCommandeDto, ReglerCompteurBody};
use ent_web_ui::{Bouton, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{euros, lien_telechargement};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn phrase_famille(f: &FamilleCommandeDto) -> String {
    let alerte = match f.etat.as_str() {
        "depasse" => " : seuil atteint, une procédure de mise en concurrence est à vérifier",
        "alerte_80" => " : plus de 80 % du seuil",
        _ => "",
    };
    format!(
        "{} : {} HT sur un seuil de {}, {} fournisseur(s){alerte}",
        f.famille,
        euros(f.montant_ht_centimes),
        euros(f.seuil_ht_centimes),
        f.nb_fournisseurs
    )
}

#[component]
pub fn CommandePublique() -> impl IntoView {
    let compteur = LocalResource::new(|| async { session::client().cg_compteur_commande().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| compteur.refetch()));
    view! {
        <section aria-labelledby="ac-publique">
            <h2 id="ac-publique" class="vs-section-titre">"Commande publique"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match compteur.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du compteur…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_) | ent_web_api::ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| compteur.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <Compteur c=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Compteur(c: CompteurCommandeDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let actif = c.actif;
    let lien = RwSignal::new(None::<(String, String)>);
    view! {
        {if !actif {
            view! { <p class="texte-attenue">"Le compteur de seuils est désactivé (il est actif par défaut dans un établissement public)."</p> }.into_any()
        } else if c.familles.is_empty() {
            view! { <p class="texte-attenue">"Aucun achat sur l'exercice ouvert."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {c.familles.iter().map(|f| view! { <li class="voy-ligne">{phrase_famille(f)}</li> }).collect_view()}
                </ul>
            }.into_any()
        }}
        {moteur.get_untracked().a("comptabilite.parametrer").then(|| view! {
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cg_regler_compteur_commande(&ReglerCompteurBody { actif: !actif }).await?;
                    Ok("Réglage enregistré.".to_string())
                })
            })>{if actif { "Désactiver le compteur" } else { "Activer le compteur" }}</Bouton>
        })}
        {moteur.get_untracked().a("achats.commander").then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let e = session::client().cg_export_engagements().await?;
                    lien.set(Some((lien_telechargement(&e.contenu, "text/csv"), e.nom)));
                    Ok(format!("{} ligne(s) d'engagement exportée(s).", e.nb_lignes))
                })
            })>"Exporter les engagements (pour Op@le)"</Bouton>
            {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Télécharger {nom}")}</a></p> })}
        })}
    }
}

#[component]
pub fn ServiceFait(commande: Uuid, ecriture: Ecriture) -> impl IntoView {
    let lien = RwSignal::new(None::<(String, String)>);
    view! {
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            ecriture.lancer(async move {
                let f = session::client().cg_attestation_service_fait(commande).await?;
                lien.set(Some((format!("data:application/pdf;base64,{}", f.contenu_base64), f.nom)));
                Ok("Attestation prête à signer.".to_string())
            })
        })>"Préparer l'attestation de service fait"</Bouton>
        {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Télécharger {nom}")}</a></p> })}
    }
}
