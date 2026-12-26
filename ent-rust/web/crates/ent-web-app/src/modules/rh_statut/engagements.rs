//! `/web/rh/mes-engagements` : mes engagements et qui me paie (RH23), mon état de service du mois et ma contestation
//! (RH24). Aucun montant.

use ent_types::paie_rh::MonEtatServiceDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::*;
use super::refuser;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageMesEngagements() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mes engagements"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mes engagements".to_string()
            sous_titre="Mes engagements, qui me paie et mon état de service.".to_string()
        />
        {move || if droits.get().personnel {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let mois = RwSignal::new(aujourdhui().format("%Y-%m").to_string());
    let objet = RwSignal::new(String::new());
    let miens = LocalResource::new(|| async { session::client().rhs_mes_engagements().await });
    let etats = LocalResource::new(move || {
        let m = mois.get();
        async move {
            match lire_mois(&m) {
                Some(m) => Some(session::client().rhs_mon_etat_service(m).await),
                None => None,
            }
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="me-engagements">
            <h2 id="me-engagements" class="vs-section-titre">"Engagements en cours"</h2>
            {move || match miens.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de mes engagements…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) => view! { <EtatVide titre="Aucun engagement" message="Aucun engagement n'est rattaché à votre compte."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| miens.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let regime = e.regime_juridique.as_deref().map_or("Régime à préciser".to_string(), |r| libelle(&REGIMES, r));
                            let payeur = e.payeur_type.as_deref().map_or("payeur à préciser".to_string(), |p| format!("payé par : {}", libelle(&PAYEURS, p)));
                            let (etat, ton) = if e.confirme { ("Confirmé", TonEtat::Ok) } else { ("À confirmer", TonEtat::Avertissement) };
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle(&NATURES_ENGAGEMENT, &e.nature_engagement)}</strong>
                                    <span>{periode(e.du, e.au)}</span>
                                    <span>{format!("{regime} · {payeur}")}</span>
                                    <Badge libelle=etat ton=ton/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="me-service">
            <h2 id="me-service" class="vs-section-titre">"Mon état de service"</h2>
            <ChampTexte id="me-mois" libelle="Mois" genre="month" valeur=mois/>
            <ChampTexte id="me-objet" libelle="Objet d'une contestation (avant arrêté, 3 à 300 caractères)" valeur=objet/>
            {move || match etats.get().flatten() {
                None => ().into_any(),
                Some(Err(ApiError::Introuvable(_))) => view! { <EtatVide titre="Aucun état" message="Aucune ligne à votre nom pour ce mois."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etats.refetch())/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| vue_etat(e, objet, ecriture)).collect_view().into_any(),
            }}
        </section>
    }
}

fn vue_etat(e: MonEtatServiceDto, objet: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let etat_id = e.etat_id;
    let ouvert = modifiable(&e.etat);
    let lignes = e
        .lignes
        .into_iter()
        .map(|l| {
            let ligne = l.id;
            let detail = l
                .heures_centiemes
                .map(heures)
                .or_else(|| l.quantite.map(|q| format!("quantité {q}")))
                .unwrap_or_default();
            view! {
                <li class="rhe-ligne">
                    <strong>{libelle(&NATURES_LIGNE, &l.nature_code)}</strong>
                    <span>{periode(l.du, Some(l.au))}</span>
                    <span>{detail}</span>
                    {ouvert.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let texte = objet.get_untracked().trim().to_string();
                            if texte.chars().count() < 3 {
                                return refuser(ecriture, "Écrivez d'abord l'objet de la contestation.");
                            }
                            ecriture.lancer(async move {
                                session::client().rhs_contester(etat_id, Some(ligne), &texte).await?;
                                objet.set(String::new());
                                Ok("Contestation envoyée.".to_string())
                            });
                        })>"Contester cette ligne"</Bouton>
                    })}
                </li>
            }
        })
        .collect_view();
    view! {
        <p>{format!("État {}", libelle_etat(&e.etat).to_lowercase())}</p>
        <ul class="rhe-liste">{lignes}</ul>
    }
}
