//! Accès à ma santé après la majorité (socle 34, lot S1, R-S13) : `/web/sante/majorite`, compte élève. L'élève
//! majeur rouvre, compte par compte, l'accès d'une personne liée, et le retire. Le serveur refuse avant la
//! majorité et décide de tout ; l'écran ne propose rien tant qu'il n'a pas pu lire.

pub mod modele;

use ent_web_api::{AccesMajeur, ApiError, CompteLie};
use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{acces_ouvert, nom_compte};

#[component]
pub fn PageAccesMajorite() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Qui voit ma santé"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Qui voit ma santé".to_string()
            sous_titre="À votre majorité, vos parents n'y ont plus accès. Vous pouvez le rouvrir, et le retirer à tout moment.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().mes_absences => view! {
                <AccesRefuse message="Cette page est réservée à l'élève majeur."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Acces/> }.into_any(),
        }}
    }
}

type Lecture = Result<(Vec<CompteLie>, Vec<AccesMajeur>), ApiError>;

async fn lire() -> Lecture {
    let client = session::client();
    let comptes = client.sante_majorite_comptes().await?;
    let acces = client.sante_majorite_acces().await?;
    Ok((comptes, acces))
}

#[component]
fn Acces() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let lecture = LocalResource::new(move || {
        let _ = version.get();
        lire()
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match lecture.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lecture.refetch())/> }.into_any(),
            Some(Ok((c, a))) => view! { <Comptes comptes=c acces=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Comptes(comptes: Vec<CompteLie>, acces: Vec<AccesMajeur>, ecriture: Ecriture) -> impl IntoView {
    if comptes.is_empty() {
        return view! { <EtatVide titre="Aucun compte lié" message="Aucune personne n'est liée à votre dossier."/> }.into_any();
    }
    let a_ouvrir = RwSignal::new(None::<(Uuid, String)>);
    let confirmer = RwSignal::new(false);
    let ouvrir = Callback::new(move |_| {
        if let Some((user, _)) = a_ouvrir.get_untracked() {
            ecriture.lancer(async move {
                session::client()
                    .sante_majorite_ouvrir(user)
                    .await
                    .map(|_| "Accès rouvert.".to_string())
            });
        }
    });
    let lignes = comptes
        .iter()
        .map(|c| {
            let user = c.user_id;
            let nom = nom_compte(&comptes, user);
            let ouvert = acces_ouvert(&acces, user);
            let n = nom.clone();
            view! {
                <li class="ui-liste__element">
                    <span class="ui-liste__titre">{nom}</span>
                    {match ouvert {
                        Some(id) => view! {
                            <Badge libelle="Accès ouvert" ton=TonEtat::Info/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().sante_majorite_revoquer(id).await.map(|_| "Accès retiré.".to_string())
                            }))>"Retirer l'accès"</Bouton>
                        }.into_any(),
                        None => view! {
                            <Badge libelle="Pas d'accès" ton=TonEtat::Neutre/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                a_ouvrir.set(Some((user, n.clone())));
                                confirmer.set(true);
                            })>"Rouvrir l'accès"</Bouton>
                        }.into_any(),
                    }}
                </li>
            }
        })
        .collect_view();
    view! {
        <ul class="ui-liste">{lignes}</ul>
        <ConfirmationDetaillee
            ouvert=confirmer
            id="maj-ouvrir"
            titre="Rouvrir l'accès à ma santé"
            message=Signal::derive(move || format!("{} pourra de nouveau voir vos informations de santé.", a_ouvrir.get().map(|c| c.1).unwrap_or_default()))
            libelle_confirmer="Rouvrir l'accès"
            on_confirmer=ouvrir
        />
    }
    .into_any()
}
