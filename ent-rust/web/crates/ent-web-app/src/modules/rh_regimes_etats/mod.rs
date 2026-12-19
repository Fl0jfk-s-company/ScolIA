//! Régimes d'engagement et états vers les payeurs externes (socle 49, lots RH23, RH24, RH-W6) : `/web/rh/regimes-etats`.
//! Engagements à revoir (confirmation du régime proposé), effectifs par régime (masqués sous le seuil), états du mois
//! (contrôle, arrêt et signature, remise). Le serveur reste l'autorité : droits `rh.regime.confirmer`, `rh.etats.exporter`,
//! `rh.etat.arreter`. Aucune donnée médicale ni aucun montant.

pub mod modele;

use chrono::NaiveDate;
use ent_types::paie_rh::{EngagementARevoirDto, EtatPayeurDto};
use ent_web_api::ApiError;
use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    libelle_controle, libelle_etat, libelle_motif, libelle_nature, libelle_traitement, mois_decale,
    phrase_effectif, phrase_mois, ton_etat,
};

#[component]
pub fn PageRegimesEtats() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Régimes et états payeurs"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Régimes et états payeurs".to_string()
            sous_titre="Qui paie chaque engagement, et l'état mensuel à remettre aux payeurs externes.".to_string()
        />
        {move || {
            let m = moteur.get();
            if droits.get().personnel
                && (m.peut_confirmer_regimes_rh() || m.peut_exporter_etats_rh() || m.peut_arreter_etats_rh())
            {
                view! { <Contenu/> }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui confirme les régimes ou prépare les états des payeurs."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ARevoir ecriture=ecriture version=version/>
        <Effectifs/>
        <EtatsDuMois ecriture=ecriture version=version/>
    }
}

#[component]
fn ARevoir(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_regimes_a_revoir(aujourdhui()).await }
    });
    view! {
        <section class="rhe-section" aria-labelledby="reg-revoir">
            <h2 id="reg-revoir" class="vs-section-titre">"Engagements à revoir"</h2>
            <p class="texte-attenue">"Aucune paie ni aucun état ne se calcule pour un engagement sans régime confirmé."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des engagements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est confirmé" message="Chaque engagement a un régime confirmé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">{l.into_iter().map(|e| ligne_a_revoir(e, ecriture)).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

fn ligne_a_revoir(e: EngagementARevoirDto, ecriture: Ecriture) -> impl IntoView {
    let engagement = e.engagement_id;
    let peut_confirmer = e.motif == "a_confirmer";
    let confirmer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let regimes = session::client().rh_regimes_engagement(engagement).await?;
            let Some(r) = regimes.iter().find(|r| r.etat == "propose") else {
                return Err(ApiError::Invalide(
                    "Aucun régime proposé à confirmer.".into(),
                ));
            };
            session::client().rh_confirmer_regime(r.id).await?;
            Ok("Régime confirmé.".to_string())
        });
    });
    view! {
        <li class="rhe-ligne">
            <strong>{libelle_nature(&e.nature_engagement)}</strong>
            <span>{libelle_motif(&e.motif)}</span>
            {peut_confirmer.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=confirmer>"Confirmer le régime proposé"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Effectifs() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        session::client()
            .rh_effectifs_par_regime(aujourdhui())
            .await
    });
    view! {
        <section class="rhe-section" aria-labelledby="reg-effectifs">
            <h2 id="reg-effectifs" class="vs-section-titre">"Effectifs par régime"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des effectifs…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun effectif" message="Aucun régime n'est encore confirmé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">{l.into_iter().map(|x| view! {
                        <li class="rhe-ligne">
                            <strong>{x.regime_juridique.replace('_', " ")}</strong>
                            <span>{libelle_traitement(&x.traitement)}</span>
                            <span>{phrase_effectif(x.effectif, x.masque)}</span>
                        </li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn EtatsDuMois(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let mois = RwSignal::new(mois_decale(aujourdhui(), 0));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let m = mois.get();
        async move { session::client().rh_etats_du_mois(m).await }
    });
    view! {
        <section class="rhe-section" aria-labelledby="reg-etats">
            <h2 id="reg-etats" class="vs-section-titre">"États du mois"</h2>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_decale(*m, -1)))>"Mois précédent"</Bouton>
                <strong aria-live="polite">{move || phrase_mois(mois.get())}</strong>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_decale(*m, 1)))>"Mois suivant"</Bouton>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des états…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <EtatVide titre="Accès limité" message="Vous ne pouvez pas lire les états des payeurs."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun état" message="Aucun état n'est préparé pour ce mois."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">{l.into_iter().map(|e| carte_etat(e, ecriture)).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

fn carte_etat(e: EtatPayeurDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = e.id;
    let controles = RwSignal::new(None::<Vec<String>>);
    let controler = Callback::new(move |_| {
        ecriture.lancer(async move {
            let c = session::client().rh_controler_etat(id).await?;
            let n = c.len();
            controles.set(Some(
                c.iter()
                    .map(|x| libelle_controle(&x.code).to_string())
                    .collect(),
            ));
            Ok(if n == 0 {
                "Aucune anomalie.".to_string()
            } else {
                format!("{n} anomalie(s) à examiner.")
            })
        });
    });
    let arreter = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().rh_arreter_etat(id).await?;
            Ok("État arrêté et signé.".to_string())
        });
    });
    let remettre = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().rh_remettre_etat(id).await?;
            Ok("Remise au payeur notée.".to_string())
        });
    });
    let rang = if e.rang > 1 {
        format!(" (rectificatif n° {})", e.rang - 1)
    } else {
        String::new()
    };
    let nb: NaiveDate = e.mois;
    view! {
        <li class="rhe-ligne">
            <strong>{format!("État de {}{rang}", phrase_mois(nb))}</strong>
            <Badge libelle=libelle_etat(&e.etat) ton=ton_etat(&e.etat, e.en_retard)/>
            {e.en_retard.then(|| view! { <Badge libelle="En retard" ton=ton_etat(&e.etat, true)/> })}
            <span class="texte-attenue">{format!("{} ligne(s)", e.lignes.len())}</span>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=controler>"Contrôler"</Bouton>
            {(e.etat == "controle").then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=arreter>"Arrêter et signer"</Bouton>
            })}
            {(e.etat == "arrete").then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=remettre>"Noter la remise"</Bouton>
            })}
            {move || controles.get().map(|c| if c.is_empty() {
                view! { <p role="status">"Aucune anomalie."</p> }.into_any()
            } else {
                view! { <ul>{c.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul> }.into_any()
            })}
        </li>
    }
}
