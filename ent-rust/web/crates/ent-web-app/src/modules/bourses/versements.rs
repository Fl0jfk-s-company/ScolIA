//! `/web/bourses/versements` : versement de la bourse aux familles en trois échéances trimestrielles (droit `bourses.gerer`,
//! jugé par le serveur). La comptabilité note la date et la référence du virement ; une échéance versée ne change plus.

use ent_web_api::{ApiError, EcheanceBourse};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{euros, options, ton_echeance, TRIMESTRES_FILTRE};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_VERSEMENTS: &str = "/web/bourses/versements";

#[component]
pub fn PageVersementsBourses() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Versements des bourses"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Versement des bourses aux familles".to_string()
            sous_titre="Trois échéances par dossier accordé en mode « versée à la famille ». Notez la date et la référence du virement.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let statut = RwSignal::new("prevue".to_string());
    let trimestre = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let s = statut.get();
        let t = trimestre.get().parse::<i16>().ok();
        async move { session::client().bourses_echeances(&s, t).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/bourses">"← Bourses nationales"</a></p>
        <div class="fgc-formulaire">
            <Selection id="brs-ech-statut" libelle="État" valeur=statut
                options=vec![
                    ("prevue".to_string(), "À verser".to_string()),
                    ("versee".to_string(), "Versées".to_string()),
                    ("annulee".to_string(), "Annulées".to_string()),
                    (String::new(), "Toutes".to_string()),
                ]/>
            <Selection id="brs-ech-trim" libelle="Trimestre" valeur=trimestre options=options(&TRIMESTRES_FILTRE)/>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des échéances…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer les bourses."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune échéance" message="Aucune échéance ne correspond. Elles se créent à l'accord d'un dossier versé à la famille."/>
            }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! { <Echeance echeance=e ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Echeance(echeance: EcheanceBourse, ecriture: Ecriture) -> impl IntoView {
    let id = echeance.id;
    let a_verser = echeance.statut == "prevue";
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = date.get_untracked();
        let r = reference.get_untracked();
        let b = d.as_bytes();
        let date_ok = b.len() == 10
            && b.iter().enumerate().all(|(i, c)| {
                if i == 4 || i == 7 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            });
        if !date_ok || r.trim().is_empty() {
            erreur.set(Some(
                "Date au format AAAA-MM-JJ et référence du virement obligatoires.".to_string(),
            ));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .bourses_verser_echeance(id, &d, r.trim())
                .await?;
            Ok("Versement enregistré.".to_string())
        });
    };
    view! {
        <article class="pile carte">
            <h3>
                {format!("{} {} · {} · trimestre {}", echeance.eleve_prenom, echeance.eleve_nom, echeance.annee_scolaire, echeance.trimestre)}" "
                <Badge libelle=echeance.statut_libelle.clone() ton=ton_echeance(&echeance.statut)/>
            </h3>
            <p>"Montant : "<strong>{euros(echeance.montant_centimes)}</strong></p>
            {echeance.versee_le.clone().map(|d| view! {
                <p>{format!("Versée le {} · référence {}", d, echeance.reference_versement.clone().unwrap_or_default())}</p>
            })}
            {a_verser.then(|| view! {
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <ChampTexte id=format!("brs-ech-d-{id}") libelle="Date du virement" valeur=date aide="Au format AAAA-MM-JJ." requis=true/>
                    <ChampTexte id=format!("brs-ech-r-{id}") libelle="Référence du virement" valeur=reference requis=true/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Marquer comme versée"</Bouton>
                    </div>
                </form>
            })}
        </article>
    }
}
