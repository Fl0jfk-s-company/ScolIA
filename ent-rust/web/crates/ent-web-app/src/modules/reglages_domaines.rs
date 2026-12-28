//! **Réglages par domaine** (`/web/parametres/domaines`) : visioconférence, suivi social et vie de
//! l'internat. Chaque bloc n'apparaît qu'avec le droit correspondant ; le serveur le revérifie.

use ent_types::internat_vie::ReglagesVieSaisieDto;
use ent_web_api::{ApiError, ParametreSuiviDto, ReglagesVisioDto};
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, LienBouton, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const CANAUX: [(&str, &str); 4] = [
    ("", "Non renseigné"),
    ("courriel_securise", "Courriel sécurisé"),
    ("formulaire", "Formulaire en ligne"),
    ("courrier", "Courrier"),
];

/// Un nombre entier dans les bornes du serveur ; le message nomme le champ.
fn entier(saisie: &str, champ: &str, min: i16, max: i16) -> Result<i16, String> {
    saisie
        .trim()
        .parse::<i16>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("{champ} : un nombre de {min} à {max}."))
}

fn texte(saisie: &str) -> Option<String> {
    Some(saisie.trim().to_string()).filter(|v| !v.is_empty())
}

/// La voie d'envoi et l'adresse vont ensemble : l'une sans l'autre ne permet pas d'envoyer.
fn coherence_crip(canal: &Option<String>, adresse: &Option<String>) -> Result<(), String> {
    if canal.is_some() == adresse.is_some() {
        Ok(())
    } else {
        Err("CRIP : indiquez la voie d'envoi et l'adresse, ou aucune des deux.".into())
    }
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PageReglagesDomaines() -> impl IntoView {
    let droits = use_droits_moteur();
    let visio = Memo::new(move |_| droits.get().a_etablissement("visio.parametrer"));
    let suivi = Memo::new(move |_| droits.get().a_etablissement("suivi.parametrer"));
    let internat = Memo::new(move |_| droits.get().a("internat.gerer"));
    view! {
        <Title text="Réglages par domaine"/>
        <EnTetePage titre="Réglages par domaine".to_string()
            sous_titre="Visio, suivi des élèves et internat.".to_string()>
            <LienBouton href="/web/parametres/etablissement" variante=Variante::Secondaire>"Autres réglages"</LienBouton>
        </EnTetePage>
        {move || (!(visio.get() || suivi.get() || internat.get())).then(|| view! {
            <AccesRefuse message="Aucun de ces réglages ne vous est ouvert."/>
        })}
        {move || visio.get().then(|| view! { <BlocVisio/> })}
        {move || suivi.get().then(|| view! { <BlocSuivi/> })}
        {move || internat.get().then(|| view! { <BlocInternat/> })}
    }
}

/// Lecture, attente et erreur communes aux quatre blocs.
macro_rules! bloc {
    ($titre:literal, $id:literal, $donnees:ident, $ecriture:ident, $formulaire:expr) => {
        view! {
            <section class="pile" aria-labelledby=$id>
                <h2 id=$id>$titre</h2>
                <RetourEcriture ecriture=$ecriture/>
                {move || match $donnees.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
                    Some(Err(e)) => view! {
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| $donnees.refetch())/>
                    }.into_any(),
                    Some(Ok(d)) => ($formulaire)(d).into_any(),
                }}
            </section>
        }
    };
}

/// Affiche l'erreur de saisie à la place d'un envoi refusé.
fn refuser(ecriture: Ecriture, message: String) {
    ecriture.erreur.set(Some(message));
}

#[component]
fn BlocVisio() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().reglages_visio().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let formulaire = move |r: ReglagesVisioDto| {
        let ouverture = RwSignal::new(r.ouverture_anticipee_min.to_string());
        let fermeture = RwSignal::new(r.fermeture_tolerance_min.to_string());
        let retard = RwSignal::new(r.retard_seuil_min.to_string());
        let filigrane = RwSignal::new(r.filigrane);
        let enregistrement = RwSignal::new(r.enregistrement_cours_permis);
        let valider = Callback::new(move |_: ()| {
            let saisie = || -> Result<ReglagesVisioDto, String> {
                Ok(ReglagesVisioDto {
                    ouverture_anticipee_min: entier(
                        &ouverture.get_untracked(),
                        "Ouverture avant le cours",
                        0,
                        30,
                    )?,
                    fermeture_tolerance_min: entier(
                        &fermeture.get_untracked(),
                        "Fermeture après le cours",
                        0,
                        60,
                    )?,
                    retard_seuil_min: entier(&retard.get_untracked(), "Retard", 1, 60)?,
                    filigrane: filigrane.get_untracked(),
                    enregistrement_cours_permis: enregistrement.get_untracked(),
                })
            };
            match saisie() {
                Ok(r) => ecriture.lancer(async move {
                    session::client().definir_reglages_visio(&r).await?;
                    Ok("Réglages de la visio enregistrés.".to_string())
                }),
                Err(m) => refuser(ecriture, m),
            }
        });
        view! {
            <div class="pile carte">
                <ChampTexte id="rv-ouverture" libelle="Salle ouverte avant le cours (minutes)" valeur=ouverture genre="number"/>
                <ChampTexte id="rv-fermeture" libelle="Salle fermée après le cours (minutes)" valeur=fermeture genre="number"/>
                <ChampTexte id="rv-retard" libelle="Élève compté en retard après (minutes)" valeur=retard genre="number"/>
                <Case id="rv-filigrane" libelle="Nom de la personne en filigrane sur l'écran partagé" coche=filigrane/>
                <Case id="rv-enregistrement" libelle="Autoriser l'enregistrement des cours" coche=enregistrement/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Enregistrer la visio"</Bouton>
            </div>
        }
    };
    bloc!("Visioconférence", "rd-visio", donnees, ecriture, formulaire)
}

#[component]
fn BlocSuivi() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().parametres_suivi().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let formulaire = move |p: ParametreSuiviDto| {
        let champ = |v: Option<String>| RwSignal::new(v.unwrap_or_default());
        let crip_libelle = champ(p.crip_libelle);
        let crip_canal = champ(p.crip_canal);
        let crip_adresse = champ(p.crip_adresse);
        let parquet_libelle = champ(p.parquet_libelle);
        let parquet_adresse = champ(p.parquet_adresse);
        let prise = RwSignal::new(p.delai_prise_heures.to_string());
        let reponse = RwSignal::new(p.delai_reponse_demande_heures.to_string());
        let relance = RwSignal::new(p.relance_ip_jours.to_string());
        let valider = Callback::new(move |_: ()| {
            let saisie = || -> Result<ParametreSuiviDto, String> {
                let canal = texte(&crip_canal.get_untracked());
                let adresse = texte(&crip_adresse.get_untracked());
                coherence_crip(&canal, &adresse)?;
                Ok(ParametreSuiviDto {
                    crip_libelle: texte(&crip_libelle.get_untracked()),
                    crip_canal: canal,
                    crip_adresse: adresse,
                    parquet_libelle: texte(&parquet_libelle.get_untracked()),
                    parquet_adresse: texte(&parquet_adresse.get_untracked()),
                    delai_prise_heures: entier(&prise.get_untracked(), "Prise en charge", 1, 168)?,
                    delai_reponse_demande_heures: entier(
                        &reponse.get_untracked(),
                        "Réponse à un élève",
                        1,
                        336,
                    )?,
                    relance_ip_jours: entier(&relance.get_untracked(), "Relance", 1, 90)?,
                })
            };
            match saisie() {
                Ok(p) => ecriture.lancer(async move {
                    session::client().definir_parametres_suivi(&p).await?;
                    Ok("Réglages du suivi enregistrés.".to_string())
                }),
                Err(m) => refuser(ecriture, m),
            }
        });
        view! {
            <div class="pile carte">
                <ChampTexte id="rs-crip" libelle="Cellule de recueil des informations préoccupantes (CRIP)" valeur=crip_libelle/>
                <Selection id="rs-crip-canal" libelle="Voie d'envoi à la CRIP" valeur=crip_canal options=options(&CANAUX)/>
                <ChampTexte id="rs-crip-adresse" libelle="Adresse de la CRIP" valeur=crip_adresse/>
                <ChampTexte id="rs-parquet" libelle="Parquet compétent" valeur=parquet_libelle/>
                <ChampTexte id="rs-parquet-adresse" libelle="Adresse du parquet" valeur=parquet_adresse/>
                <ChampTexte id="rs-prise" libelle="Préoccupation à prendre en charge sous (heures)" valeur=prise genre="number"/>
                <ChampTexte id="rs-reponse" libelle="Demande d'un élève : réponse attendue sous (heures)" valeur=reponse genre="number"/>
                <ChampTexte id="rs-relance" libelle="Information préoccupante sans retour : relance après (jours)" valeur=relance genre="number"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Enregistrer le suivi"</Bouton>
            </div>
        }
    };
    bloc!(
        "Suivi des élèves",
        "rd-suivi",
        donnees,
        ecriture,
        formulaire
    )
}

#[component]
fn BlocInternat() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().reglages_vie_internat().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let formulaire = move |r: ent_types::internat_vie::ReglagesVieDto| {
        let encadrant = RwSignal::new(r.groupe_eleves_par_encadrant.to_string());
        let preavis = RwSignal::new(r.groupe_preavis_heures.to_string());
        let retour = RwSignal::new(r.groupe_tolerance_retour_minutes.to_string());
        let etude = RwSignal::new(r.etude_delai_absence_minutes.to_string());
        let valider = Callback::new(move |_: ()| {
            let saisie = || -> Result<ReglagesVieSaisieDto, String> {
                Ok(ReglagesVieSaisieDto {
                    groupe_eleves_par_encadrant: Some(entier(
                        &encadrant.get_untracked(),
                        "Élèves par accompagnateur",
                        1,
                        60,
                    )?),
                    groupe_preavis_heures: Some(entier(
                        &preavis.get_untracked(),
                        "Préavis",
                        0,
                        720,
                    )?),
                    groupe_tolerance_retour_minutes: Some(entier(
                        &retour.get_untracked(),
                        "Tolérance de retour",
                        0,
                        240,
                    )?),
                    etude_delai_absence_minutes: Some(entier(
                        &etude.get_untracked(),
                        "Absence à l'étude",
                        1,
                        240,
                    )?),
                })
            };
            match saisie() {
                Ok(r) => ecriture.lancer(async move {
                    session::client().definir_reglages_vie_internat(&r).await?;
                    Ok("Réglages de l'internat enregistrés.".to_string())
                }),
                Err(m) => refuser(ecriture, m),
            }
        });
        view! {
            <div class="pile carte">
                <ChampTexte id="ri-encadrant" libelle="Activités : élèves par accompagnateur" valeur=encadrant genre="number"/>
                <ChampTexte id="ri-preavis" libelle="Activités : à déclarer à l'avance (heures)" valeur=preavis genre="number"/>
                <ChampTexte id="ri-retour" libelle="Retour en retard signalé après (minutes)" valeur=retour genre="number"/>
                <ChampTexte id="ri-etude" libelle="Élève absent à l'étude signalé après (minutes)" valeur=etude genre="number"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Enregistrer l'internat"</Bouton>
            </div>
        }
    };
    bloc!(
        "Vie de l'internat",
        "rd-internat",
        donnees,
        ecriture,
        formulaire
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nombre_hors_bornes_est_refuse_avec_le_nom_du_champ() {
        assert_eq!(entier(" 5 ", "Délai", 2, 15), Ok(5));
        for saisie in ["1", "16", "", "cinq", "2,5"] {
            let e = entier(saisie, "Délai", 2, 15).unwrap_err();
            assert_eq!(e, "Délai : un nombre de 2 à 15.");
        }
    }

    #[test]
    fn la_voie_et_l_adresse_de_la_crip_vont_ensemble() {
        let a = || Some("x".to_string());
        assert!(coherence_crip(&None, &None).is_ok());
        assert!(coherence_crip(&a(), &a()).is_ok());
        assert!(coherence_crip(&a(), &None).is_err());
        assert!(coherence_crip(&None, &a()).is_err());
    }
}
