//! Bloc « Fournisseur de la comptabilité » d'un prestataire : rattacher, créer depuis le prestataire, détacher, historique
//! des commandes. Le serveur décide des droits (`voyages.argent` ou `fournisseurs.gerer`), du dédoublonnage et des refus ;
//! le bloc est absent quand il répond 403 ou 404. Aucun nom d'élève ni coordonnée bancaire n'est affiché.

use ent_web_api::{ApiError, TiersDto};
use ent_web_ui::{Badge, Bouton, Confirmation, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_tiers::{
    ligne_commande, message_rattachement, phrase_candidat, phrase_lien, rattachable,
    MESSAGE_CREATION, MESSAGE_DETACHEMENT,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn FournisseurComptabilite(pid: Uuid, nom: String) -> impl IntoView {
    let tiers =
        LocalResource::new(move || async move { session::client().prestataire_tiers(pid).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tiers.refetch()));
    view! {
        {move || match tiers.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement du fournisseur lié…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tiers.refetch())/> }.into_any(),
            Some(Ok(t)) => view! {
                <div class="voy-motif" role="group" aria-label=format!("Fournisseur de la comptabilité de {nom}")>
                    <h3 class="vs-section-titre">"Fournisseur de la comptabilité"</h3>
                    <RetourEcriture ecriture=ecriture/>
                    <ContenuTiers pid=pid t=t ecriture=ecriture/>
                    <Commandes pid=pid/>
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn ContenuTiers(pid: Uuid, t: TiersDto, ecriture: Ecriture) -> impl IntoView {
    let peut = t.peut_gerer;
    let detacher = RwSignal::new(false);
    let creer = RwSignal::new(false);
    match t.lien {
        Some(l) => view! {
            <p>
                <Badge libelle="Lié" ton=TonEtat::Ok/>
                {format!(" {}", phrase_lien(&l))}
            </p>
            {peut.then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| detacher.set(true))>"Détacher du fournisseur…"</Bouton>
            })}
            <Confirmation ouvert=detacher id=format!("voy-tiers-detacher-{pid}") titre="Détacher du fournisseur"
                message=MESSAGE_DETACHEMENT libelle_confirmer="Détacher" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().prestataire_tiers_detacher(pid).await?;
                    Ok("Prestataire détaché du fournisseur.".to_string())
                }))/>
        }.into_any(),
        None => view! {
            <p class="texte-attenue">"Aucun fournisseur de la comptabilité n'est lié à ce prestataire."</p>
            {if t.candidats.is_empty() {
                view! { <p class="texte-attenue">"Aucun fournisseur existant ne ressemble à ce prestataire (même SIREN ou même raison sociale)."</p> }.into_any()
            } else {
                view! {
                    <p>"Fournisseurs qui lui ressemblent :"</p>
                    <ul class="voy-liste voy-liste--simple">
                        {t.candidats.into_iter().map(|c| view! { <Candidat pid=pid c=c peut=peut ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {peut.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| creer.set(true))>"Créer le fournisseur depuis ce prestataire…"</Bouton>
                <p class="texte-attenue">"Si un fournisseur de même SIREN ou de même nom existe déjà, la création est refusée : il faut le rattacher."</p>
            })}
            <Confirmation ouvert=creer id=format!("voy-tiers-creer-{pid}") titre="Créer le fournisseur"
                message=MESSAGE_CREATION libelle_confirmer="Créer le fournisseur" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().prestataire_tiers_creer(pid).await?;
                    Ok("Fournisseur créé et lié.".to_string())
                }))/>
        }.into_any(),
    }
}

#[component]
fn Candidat(
    pid: Uuid,
    c: ent_web_api::CandidatFournisseurDto,
    peut: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let fid = c.fournisseur_id;
    let message = message_rattachement(&c);
    let acc = format!("Rattacher au fournisseur {}", c.raison_sociale);
    view! {
        <li class="voy-ligne">
            <span>{phrase_candidat(&c)}</span>
            {(peut && rattachable(&c)).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=acc
                    on_click=Callback::new(move |_| ouvert.set(true))>"Rattacher…"</Bouton>
            })}
            <Confirmation ouvert=ouvert id=format!("voy-tiers-rattacher-{fid}") titre="Rattacher au fournisseur"
                message=message libelle_confirmer="Rattacher" libelle_annuler="Retour"
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().prestataire_tiers_rattacher(pid, fid).await?;
                    Ok("Prestataire rattaché au fournisseur.".to_string())
                }))/>
        </li>
    }
}

/// Historique des commandes passées au prestataire (numéro, sortie, statut, montant, dates).
#[component]
fn Commandes(pid: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().prestataire_commandes(pid).await },
        );
    view! {
        {move || match liste.get() {
            None => ().into_any(),
            Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => view! { <p class="texte-attenue">"Aucune commande passée à ce prestataire."</p> }.into_any(),
            Some(Ok(v)) => view! {
                <h4>"Historique des commandes"</h4>
                <ul class="voy-liste voy-liste--simple">
                    {v.iter().map(|c| view! { <li class="voy-ligne">{ligne_commande(c)}</li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
