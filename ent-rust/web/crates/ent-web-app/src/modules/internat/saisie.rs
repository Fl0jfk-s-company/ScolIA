//! **Saisie de la nuit** (socle 41, lots I4 et I5) : écrire un fait de liaison pour le jour, déclarer un événement.
//! Page `/web/internat/saisie`.
//!
//! Routes d'`ent-api` utilisées, inchangées : `POST /internat/liaison`, `POST /internat/evenements`, codes de liaison et
//! liste des présents (pour choisir l'élève). Aucune information de santé dans un texte libre : le serveur le rappelle
//! et l'écran le dit avant la saisie. Le serveur juge les droits, la portée et la protection des élèves.

use ent_web_ui::{Bouton, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::modele_demandes::{
    composer_evenement, composer_liaison, options_eleves, NATURES_EVENEMENT, NIVEAUX_EVENEMENT,
    ROLES_PARTICIPANT,
};

#[component]
pub fn PageSaisieNuit() -> impl IntoView {
    let eleves =
        LocalResource::new(move || async move { session::client().internat_presents().await });
    let codes =
        LocalResource::new(move || async move { session::client().internat_codes_liaison().await });
    view! {
        <Title text="Internat : saisie de la nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Saisie de la nuit".to_string()
            sous_titre="Un fait pour le jour, ou un événement. N'écrivez aucune information de santé dans un texte libre.".to_string()
        />
        {move || match (eleves.get(), codes.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| codes.refetch())/> }.into_any(),
            (Some(Ok(p)), Some(Ok(c))) => {
                let options = options_eleves(&p);
                let codes: Vec<(String, String)> = c.into_iter().filter(|x| x.actif).map(|x| (x.code, x.libelle)).collect();
                view! {
                    <FormLiaison eleves=options.clone() codes=codes/>
                    <FormEvenement eleves=options/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn FormLiaison(eleves: Vec<(String, String)>, codes: Vec<(String, String)>) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let code = RwSignal::new(codes.first().map(|c| c.0.clone()).unwrap_or_default());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| texte.set(String::new())));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_liaison(
            &eleve.get_untracked(),
            &code.get_untracked(),
            &texte.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().internat_ecrire_liaison(&saisie).await?;
                    Ok("Fait de liaison enregistré.".to_string())
                });
            }
        }
    };
    let mut options_eleve = vec![(String::new(), "Choisir…".to_string())];
    options_eleve.extend(eleves);
    view! {
        <section class="classe-section" aria-labelledby="sa-lia">
            <h2 id="sa-lia">"Fait de liaison pour le jour"</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="sa-lia-eleve" libelle="Élève" valeur=eleve options=options_eleve/>
                <Selection id="sa-lia-code" libelle="Fait" valeur=code options=codes/>
                <ZoneTexte id="sa-lia-texte" libelle="Précision (facultative)" valeur=texte
                    aide="Pas d'information de santé. La vie scolaire de jour ne lit jamais ce texte."/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer le fait"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn FormEvenement(eleves: Vec<(String, String)>) -> impl IntoView {
    let nature = RwSignal::new("incident".to_string());
    let niveau = RwSignal::new("important".to_string());
    let eleve = RwSignal::new(String::new());
    let role = RwSignal::new("present".to_string());
    let complement = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| complement.set(String::new())));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_evenement(
            &nature.get_untracked(),
            &niveau.get_untracked(),
            &complement.get_untracked(),
            &eleve.get_untracked(),
            &role.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .internat_declarer_evenement(&saisie)
                        .await?;
                    Ok("Événement déclaré.".to_string())
                });
            }
        }
    };
    let en = |t: &[(&str, &str)]| -> Vec<(String, String)> {
        t.iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
            .collect()
    };
    let mut options_eleve = vec![(String::new(), "Aucun élève précis".to_string())];
    options_eleve.extend(eleves);
    view! {
        <section class="classe-section" aria-labelledby="sa-eve">
            <h2 id="sa-eve">"Déclarer un événement"</h2>
            <form on:submit=envoyer novalidate=true>
                <Selection id="sa-eve-nature" libelle="Nature" valeur=nature options=en(&NATURES_EVENEMENT)/>
                <Selection id="sa-eve-niveau" libelle="Niveau" valeur=niveau options=en(&NIVEAUX_EVENEMENT)/>
                <Selection id="sa-eve-eleve" libelle="Élève concerné (facultatif)" valeur=eleve options=options_eleve/>
                <Selection id="sa-eve-role" libelle="Son rôle" valeur=role options=en(&ROLES_PARTICIPANT)/>
                <ZoneTexte id="sa-eve-comp" libelle="Ce qui s'est passé (facultatif)" valeur=complement
                    aide="Faits seulement, sans information de santé."/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Déclarer l'événement"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
