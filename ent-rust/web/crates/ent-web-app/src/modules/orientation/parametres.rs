//! Paramètres de l'année : demi-journées prévues, dates de contrôle des « sans solution », mode « doublon ».

use chrono::NaiveDate;
use ent_web_api::ParametreAnneeOri;
use ent_web_ui::{Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date_fr, libelle_mode};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Parametres(annee: Uuid) -> impl IntoView {
    let p = LocalResource::new(move || async move { session::client().ori_parametre(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| p.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match p.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
            Some(Ok(v)) => view! { <Formulaire annee=annee valeur=v ecriture=ecriture/> }.into_any(),
        }}
    }
}

fn date_opt(t: &str) -> Result<Option<NaiveDate>, ()> {
    let t = t.trim();
    if t.is_empty() {
        Ok(None)
    } else {
        t.parse().map(Some).map_err(|_| ())
    }
}

#[component]
fn Formulaire(annee: Uuid, valeur: ParametreAnneeOri, ecriture: Ecriture) -> impl IntoView {
    let demi = RwSignal::new(valeur.demi_journees_prevues_defaut.to_string());
    let controle = RwSignal::new(
        valeur
            .date_controle_sans_solution
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let cloture = RwSignal::new(
        valeur
            .date_cloture_suivi
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let confirme = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let version = valeur.version;
    let reel = valeur.mode_campagne == "reel";
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(n), Ok(c), Ok(f)) = (
            demi.get_untracked().trim().parse::<i16>(),
            date_opt(&controle.get_untracked()),
            date_opt(&cloture.get_untracked()),
        ) else {
            erreur.set(Some(
                "Nombre de demi-journées entier ; dates au format AAAA-MM-JJ.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .ori_modifier_parametre(annee, n, c, f, version)
                .await?;
            Ok("Paramètres enregistrés.".to_string())
        });
    };
    let basculer = move |vers: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .ori_decider_mode(annee, vers, version, confirme.get_untracked())
                .await?;
            Ok(if vers == "reel" {
                "Mode réel activé.".to_string()
            } else {
                "Retour au mode doublon.".to_string()
            })
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="ori-param">
            <h2 id="ori-param" class="vs-section-titre">"Paramètres de l'année"</h2>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ori-demi" libelle="Demi-journées d'orientation prévues par niveau" valeur=demi genre="number" aide="Préréglage de 4, modifiable." requis=true/>
                <ChampTexte id="ori-controle" libelle="Contrôle des élèves sans solution" valeur=controle aide="AAAA-MM-JJ, par exemple le 1er juillet. Facultatif."/>
                <ChampTexte id="ori-cloture" libelle="Clôture du suivi" valeur=cloture aide="AAAA-MM-JJ, par exemple le 1er septembre. Facultatif."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </section>
        <section class="fgc-section" aria-labelledby="ori-mode">
            <h2 id="ori-mode" class="vs-section-titre">"Mode de la campagne"</h2>
            <p>
                <Badge libelle=if reel { "Réel" } else { "Doublon" } ton=if reel { TonEtat::Ok } else { TonEtat::Avertissement }/>
                " " {libelle_mode(&valeur.mode_campagne)}
                {valeur.mode_decide_le.map(|d| format!(" (décidé le {})", date_fr(d.date_naive())))}
            </p>
            {if reel {
                view! {
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| basculer("doublon"))>"Revenir au mode doublon"</Bouton>
                    </div>
                }.into_any()
            } else {
                view! {
                    <Alerte niveau=Niveau::Avertissement titre="Passer en mode réel autorise les envois aux familles et aux élèves. Décision de la direction."/>
                    <Case id="ori-confirme" libelle="Je confirme : la campagne se tient dans ScolIA, les familles peuvent être informées." coche=confirme/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| basculer("reel"))>"Passer en mode réel"</Bouton>
                    </div>
                }.into_any()
            }}
        </section>
    }
}
