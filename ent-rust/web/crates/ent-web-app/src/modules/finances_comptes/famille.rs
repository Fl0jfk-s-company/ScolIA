//! Répartition de la facture entre les payeurs, côté famille : `/web/repartition-payeurs`. Quand le secrétariat propose
//! de répartir la facture d'un élève entre plusieurs payeurs sans pièce de répartition, **chaque payeur désigné** doit
//! accepter : rien ne change tant qu'un payeur n'a pas répondu (R-F30). Le payeur ne voit que l'élève, la catégorie, la
//! date d'effet, **sa** part et le nombre des autres payeurs : jamais leur identité ni leur part. Un refus ne change
//! rien et prévient le secrétariat. Le serveur décide de tout ; l'écran relaie.

use ent_web_api::finances_comptes_types::DesignationAAccepterDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{libelle_categorie, phrase_autres_payeurs, phrase_reponse, pourcentage};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_REPARTITION: &str = "/web/repartition-payeurs";

#[component]
pub fn PageRepartitionFamille() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Répartition de la facture"/>
        <EnTetePage
            surtitre="Factures".to_string()
            titre="Répartition de la facture".to_string()
            sous_titre="Les changements de payeur qui attendent votre réponse.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().portail_famille => {
                view! { <AccesRefuse message="Cette page est réservée aux familles."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().finances_designations_a_accepter().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez aucune répartition à traiter."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à traiter" message="Aucun changement de payeur n'attend votre réponse."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="fgc-liste">
                    {l.into_iter().map(|d| view! { <Proposition d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Proposition(d: DesignationAAccepterDto, ecriture: Ecriture) -> impl IntoView {
    let groupe = d.groupe_id;
    let accepter_ouvert = RwSignal::new(false);
    let refuser_ouvert = RwSignal::new(false);
    let repondre = move |accepte: bool| {
        ecriture.lancer(async move {
            let r = session::client()
                .finances_repondre_designation(groupe, accepte)
                .await?;
            Ok(phrase_reponse(accepte, &r.statut))
        });
    };
    let titre = format!(
        "{} · {} à partir du {}",
        d.eleve_prenom,
        libelle_categorie(&d.categorie),
        d.date_effet.format("%d/%m/%Y")
    );
    let autres = phrase_autres_payeurs(d.autres_payeurs);
    view! {
        <li class="fgc-ligne fgc-ligne--colonne">
            <div class="fgc-ligne">
                <strong>{titre.clone()}</strong>
                <Badge libelle="Réponse attendue" ton=TonEtat::Avertissement/>
            </div>
            <ul class="fgc-liste">
                {d.mes_parts.into_iter().map(|p| view! {
                    <li>{format!("Votre part : {} ({})", pourcentage(p.part_bps), p.libelle)}</li>
                }).collect_view()}
            </ul>
            <p class="texte-attenue">{autres}</p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire libelle_accessible=format!("Accepter la répartition : {titre}")
                    on_click=Callback::new(move |_| accepter_ouvert.set(true))>"Accepter"</Bouton>
                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Refuser la répartition : {titre}")
                    on_click=Callback::new(move |_| refuser_ouvert.set(true))>"Refuser"</Bouton>
            </div>
            <ConfirmationDetaillee
                ouvert=accepter_ouvert
                id=format!("fgf-accepter-{groupe}")
                titre="Accepter la répartition"
                message="Vous acceptez de payer la part indiquée. La répartition ne s'applique que lorsque tous les payeurs désignés l'ont acceptée."
                libelle_confirmer="Accepter"
                on_confirmer=Callback::new(move |_| repondre(true))
            />
            <ConfirmationDetaillee
                ouvert=refuser_ouvert
                id=format!("fgf-refuser-{groupe}")
                titre="Refuser la répartition"
                message="Vous refusez cette répartition. Rien ne change pour l'instant et le secrétariat est prévenu : il pourra vous demander une pièce (jugement, convention) ou un accord."
                libelle_confirmer="Refuser"
                danger=true
                on_confirmer=Callback::new(move |_| repondre(false))
            />
        </li>
    }
}
