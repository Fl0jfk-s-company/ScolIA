//! `/web/apprentissage` : suivi des apprentis (socle 51, lots PBA9 et PBA10). Alertes de risque de rupture à traiter, dérogations de
//! travaux réglementés (échéances à 30 jours, retrait), référents handicap et mobilité. Le serveur juge les droits et les règles ;
//! l'écran affiche. Aucune donnée médicale n'existe dans ces écrans : un avis d'aptitude n'est qu'une date.

use ent_web_api::{AlerteApprentissage, ApiError, DerogationTravaux, ReferentApprentissage};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_APPRENTISSAGE: &str = "/web/apprentissage";

/// Libellé d'une nature d'alerte.
pub fn libelle_nature_alerte(nature: &str) -> &'static str {
    match nature {
        "risque_rupture" => "Risque de rupture",
        "difficulte" => "Difficulté",
        _ => "Autre",
    }
}

pub fn libelle_referent(nature: &str) -> &'static str {
    match nature {
        "handicap" => "Référent handicap",
        "mobilite" => "Référent mobilité",
        _ => "Référent",
    }
}

/// Ton d'une échéance : échue, proche (moins de 30 jours) ou lointaine.
pub fn ton_echeance(jours_restants: i64) -> TonEtat {
    if jours_restants < 0 {
        TonEtat::Mal
    } else if jours_restants <= 30 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    }
}

pub fn texte_echeance(jours_restants: i64) -> String {
    match jours_restants {
        j if j < 0 => format!("échue depuis {} jour(s)", -j),
        0 => "échéance aujourd'hui".to_string(),
        j => format!("dans {j} jour(s)"),
    }
}

#[component]
pub fn PageApprentissageSuivi() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Apprentis"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Suivi des apprentis".to_string()
            sous_titre="Alertes de rupture, dérogations de travaux réglementés et référents.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Alertes/><Derogations/><Referents/> }.into_any(),
        }}
    }
}

#[component]
fn Alertes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_alertes().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-alertes">
            <h2 id="ap-alertes" class="vs-section-titre">"Alertes à traiter"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au suivi des apprentis."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune alerte" message="Aucun risque de rupture n'est signalé."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <UneAlerte alerte=a ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn UneAlerte(alerte: AlerteApprentissage, ecriture: Ecriture) -> impl IntoView {
    let id = alerte.id;
    let traitement = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = traitement.get_untracked();
        if t.trim().is_empty() {
            erreur.set(Some("Indiquez ce qui a été fait.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .apprentissage_traiter_alerte(id, t.trim())
                .await?;
            Ok("Alerte traitée.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <h3>
                {libelle_nature_alerte(&alerte.nature)}" "
                <Badge libelle="À traiter" ton=TonEtat::Avertissement/>
            </h3>
            <p>{alerte.description}</p>
            <p class="fgc-aide">"Signalée le "{alerte.a.date_naive().to_string()}</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ap-trait-{id}") libelle="Traitement" valeur=traitement requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Marquer comme traitée"</Bouton>
                </div>
            </form>
        </article>
    }
}

#[component]
fn Derogations() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().apprentissage_derogations().await });
    let echeances =
        LocalResource::new(|| async { session::client().apprentissage_echeances(30).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        echeances.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="ap-derog">
            <h2 id="ap-derog" class="vs-section-titre">"Dérogations de travaux réglementés"</h2>
            {move || match echeances.get() {
                Some(Ok(e)) if !e.is_empty() => view! {
                    <Alerte niveau=Niveau::Avertissement titre="Échéances à moins de 30 jours">
                        <ul>{e.into_iter().map(|x| view! {
                            <li>{x.lieu_libelle}" : "{x.echeance.to_string()}" ("{texte_echeance(x.jours_restants)}")"</li>
                        }).collect_view()}</ul>
                    </Alerte>
                }.into_any(),
                _ => ().into_any(),
            }}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au registre des dérogations."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune dérogation" message="Aucune déclaration n'est enregistrée."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|d| view! { <UneDerogation derogation=d ecriture=ecr/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn UneDerogation(derogation: DerogationTravaux, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = derogation.id;
    let retiree = derogation.retiree_le.is_some();
    let jours = (derogation.echeance - aujourdhui()).num_days();
    view! {
        <article class="pile carte">
            <h3>
                {derogation.lieu_libelle}" "
                {if retiree {
                    view! { <Badge libelle="Retirée" ton=TonEtat::Neutre/> }.into_any()
                } else {
                    view! { <Badge libelle=texte_echeance(jours) ton=ton_echeance(jours)/> }.into_any()
                }}
            </h3>
            <p>"Déclarée le "{derogation.declaree_le.to_string()}", échéance le "{derogation.echeance.to_string()}"."</p>
            {(!retiree).then(|| view! {
                <div class="fgc-actions">
                    <Bouton
                        variante=Variante::Secondaire
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().apprentissage_retirer_derogation(id, aujourdhui()).await?;
                                Ok("Dérogation retirée : les mineurs concernés ne pourront plus s'inscrire en atelier.".to_string())
                            });
                        })
                    >"Retirer cette dérogation"</Bouton>
                </div>
            })}
        </article>
    }
}

#[component]
fn Referents() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_referents().await });
    view! {
        <section class="fgc-section" aria-labelledby="ap-ref">
            <h2 id="ap-ref" class="vs-section-titre">"Référents"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun référent" message="Aucun référent handicap ni mobilité n'est désigné."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|r: ReferentApprentissage| view! {
                    <li>{libelle_referent(&r.nature)}" depuis le "{r.du.to_string()}{r.au.map(|a| format!(" jusqu'au {a}"))}</li>
                }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_nature_alerte("risque_rupture"), "Risque de rupture");
        assert_eq!(libelle_referent("mobilite"), "Référent mobilité");
        assert_eq!(texte_echeance(-3), "échue depuis 3 jour(s)");
        assert_eq!(texte_echeance(0), "échéance aujourd'hui");
        assert_eq!(texte_echeance(12), "dans 12 jour(s)");
        assert!(matches!(ton_echeance(-1), TonEtat::Mal));
        assert!(matches!(ton_echeance(30), TonEtat::Avertissement));
        assert!(matches!(ton_echeance(31), TonEtat::Ok));
    }
}
