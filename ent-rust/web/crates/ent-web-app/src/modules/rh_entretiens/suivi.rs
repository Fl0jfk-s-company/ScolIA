//! Planifier un entretien et suivre ceux d'une personne (socle 49, RH8) : tenue, partie de l'employeur du compte rendu,
//! signature, annulation. La personne se choisit **par son nom**. La partie du salarié se rédige et se signe dans son espace.

use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    composer_planification, composer_texte, libelle_etat, libelle_type, peut_annuler, peut_ecrire,
    peut_signer_employeur, peut_tenir, phrase_entretien, phrase_signatures, ton_etat,
    TYPES_PLANIFIABLES,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn SuiviEntretiens() -> impl IntoView {
    let noms = LocalResource::new(|| async { session::client().rh_salaries_noms().await });
    view! {
        {move || match noms.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des personnes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| noms.refetch())/> }.into_any(),
            Some(Ok(n)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(n.into_iter().map(|x| (x.salarie_id.to_string(), x.nom)));
                view! { <Corps personnes=options/> }.into_any()
            }
        }}
    }
}

#[component]
fn Corps(personnes: Vec<(String, String)>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let personne = RwSignal::new(String::new());
    let type_e = RwSignal::new(String::new());
    let prevu = RwSignal::new(String::new());
    let reprise = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let mut options_type = vec![(String::new(), "Choisir…".to_string())];
    options_type.extend(
        TYPES_PLANIFIABLES
            .iter()
            .map(|c| (c.to_string(), libelle_type(c).to_string())),
    );
    let liste = LocalResource::new(move || {
        let (_, p) = (version.get(), personne.get());
        async move {
            match Uuid::parse_str(&p) {
                Ok(id) => session::client()
                    .rh_entretiens_du_salarie(id)
                    .await
                    .map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let planifier = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_planification(
            &personne.get_untracked(),
            &type_e.get_untracked(),
            &prevu.get_untracked(),
            &reprise.get_untracked(),
        );
        ecriture.lancer(async move {
            let (s, t, p, r) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_planifier_entretien(s, &t, p, r)
                .await?;
            prevu.set(String::new());
            reprise.set(String::new());
            Ok("Entretien planifié.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="ent-suivi">
            <h2 id="ent-suivi" class="vs-section-titre">"Planifier et suivre les entretiens d'une personne"</h2>
            <Selection id="es-personne" libelle="Personne" valeur=personne options=personnes requis=true/>
            <form class="rhe-actions" on:submit=planifier novalidate=true>
                <Selection id="es-type" libelle="Type d'entretien" valeur=type_e options=options_type requis=true/>
                <ChampTexte id="es-prevu" libelle="Prévu le" genre="date" valeur=prevu requis=true/>
                <ChampTexte id="es-reprise" libelle="Reprise (retour d'absence)" genre="date" valeur=reprise/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Planifier"</Bouton>
            </form>
            <div class="rhe-actions">
                <ChampTexte id="es-texte" libelle="Compte rendu, partie de l'employeur (4 000 caractères au plus)" valeur=texte/>
            </div>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des entretiens…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucun entretien" message="Aucun entretien n'est enregistré pour cette personne."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| {
                            let id = e.id;
                            let (tenir, ecrire, signer, annuler) = (peut_tenir(&e.etat), peut_ecrire(&e.etat), peut_signer_employeur(&e), peut_annuler(&e.etat));
                            let (phrase, sign) = (phrase_entretien(&e), phrase_signatures(&e));
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{phrase}</strong>
                                    <Badge libelle=libelle_etat(&e.etat) ton=ton_etat(&e.etat)/>
                                    <span class="texte-attenue">{sign}</span>
                                    {tenir.then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_tenir_entretien(id, aujourdhui()).await?;
                                                Ok("Entretien marqué tenu à la date du jour.".to_string())
                                            });
                                        })>"Marquer tenu"</Bouton>
                                    })}
                                    {ecrire.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let t = texte.get_untracked();
                                            ecriture.lancer(async move {
                                                let t = composer_texte(&t).map_err(ApiError::Invalide)?;
                                                session::client().rh_ecrire_partie_entretien(id, "employeur", &t).await?;
                                                texte.set(String::new());
                                                Ok("Partie de l'employeur enregistrée.".to_string())
                                            });
                                        })>"Enregistrer la partie de l'employeur"</Bouton>
                                    })}
                                    {signer.then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_signer_partie_entretien(id, "employeur").await?;
                                                Ok("Partie de l'employeur signée.".to_string())
                                            });
                                        })>"Signer la partie de l'employeur"</Bouton>
                                    })}
                                    {annuler.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_annuler_entretien(id).await?;
                                                Ok("Entretien annulé.".to_string())
                                            });
                                        })>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
