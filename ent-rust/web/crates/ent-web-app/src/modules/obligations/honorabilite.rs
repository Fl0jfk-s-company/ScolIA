//! Suivi du contrôle d'honorabilité : qui reste à vérifier, ce qui arrive à échéance. Jamais le contenu d'un casier.

use ent_types::obligations::{
    AdulteHonorabiliteDto, NouvelAdulteBody, ReglageHonorabiliteDto, VerificationHonorabiliteBody,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{date_fr, libelle, libelle_etat, options, CATEGORIES, ORIGINES, STATUTS};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageHonorabilite() -> impl IntoView {
    let moteur = use_droits_moteur();
    let autorise = Memo::new(move |_| {
        moteur
            .get()
            .a_etablissement("personnels.confidentiel.gerer")
    });
    view! {
        <Title text="Contrôle d'honorabilité"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Contrôle d'honorabilité".to_string()
            sous_titre="Tout adulte au contact des élèves : avant de commencer, puis au moins une fois par an. L'ENT garde le résultat et la date, jamais le contenu du document.".to_string()
        />
        {move || if autorise.get() {
            view! { <Suivi/> }.into_any()
        } else {
            view! { <AccesRefuse message="Ce suivi est réservé à la direction et aux personnes qu'elle désigne."/> }.into_any()
        }}
    }
}

#[component]
fn Suivi() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().honorabilite_adultes().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="ho-liste">
            <h2 id="ho-liste" class="vs-section-titre">"Adultes suivis"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne à suivre" message="Le personnel apparaît ici dès qu'il a un compte."/> }.into_any(),
                Some(Ok(l)) => {
                    let a_faire = l.iter().filter(|a| a.etat != "valide").count();
                    view! {
                        <p>{format!("{a_faire} à traiter sur {}.", l.len())}</p>
                        <ul class="ui-liste">
                            {l.into_iter().map(|a| view! { <Ligne a=a version=version/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        <NouvelAdulte version=version/>
        <Reglage/>
    }
}

#[component]
fn Ligne(a: AdulteHonorabiliteDto, version: RwSignal<u32>) -> impl IntoView {
    let cle = a
        .user_id
        .or(a.personne_id)
        .map(|u| u.to_string())
        .unwrap_or_default();
    let ouvert = RwSignal::new(false);
    let statut = RwSignal::new("valide".to_string());
    let origine = RwSignal::new("attestation".to_string());
    let date = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let (user_id, personne_id) = (a.user_id, a.personne_id);
    let enregistrer = move || {
        let Ok(verifie_le) = date.get_untracked().trim().parse() else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date de la vérification.".into()));
        };
        let b = VerificationHonorabiliteBody {
            user_id,
            personne_id,
            statut: statut.get_untracked(),
            origine: origine.get_untracked(),
            verifie_le,
            echeance: None,
        };
        ecriture.lancer(async move {
            session::client().honorabilite_verifier(&b).await?;
            Ok("Vérification enregistrée.".to_string())
        });
    };
    let retirer = Callback::new(move |_| {
        if let Some(id) = personne_id {
            ecriture.lancer(async move {
                session::client().honorabilite_retirer_adulte(id).await?;
                Ok("Retiré du suivi.".to_string())
            });
        }
    });
    let ton = match a.etat.as_str() {
        "valide" => TonEtat::Ok,
        "bientot_echue" => TonEtat::Avertissement,
        _ => TonEtat::Mal,
    };
    let qui = if a.personne_id.is_some() {
        libelle(&CATEGORIES, &a.categorie)
    } else {
        "Personnel".to_string()
    };
    let echeance = a.echeance.map(|e| format!(", jusqu'au {}", date_fr(e)));
    let id_statut = format!("ho-statut-{cle}");
    let id_origine = format!("ho-origine-{cle}");
    let id_date = format!("ho-date-{cle}");
    view! {
        <li class="pile">
            <p>
                <strong>{a.nom.clone()}</strong>" "{qui}" "
                <Badge libelle=libelle_etat(&a.etat).to_string() ton=ton/>
                {echeance}
            </p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                "Noter une vérification"
            </Bouton>
            {personne_id.is_some().then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=retirer>"Ne vient plus"</Bouton>
            })}
            {move || ouvert.get().then(|| view! {
                <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
                    <Selection id=id_statut.clone() libelle="Résultat" valeur=statut options=options(&STATUTS)/>
                    <Selection id=id_origine.clone() libelle="Origine" valeur=origine options=options(&ORIGINES)/>
                    <ChampTexte id=id_date.clone() libelle="Date de la vérification" valeur=date genre="date"/>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </form>
            })}
            <RetourEcriture ecriture=ecriture/>
        </li>
    }
}

#[component]
fn NouvelAdulte(version: RwSignal<u32>) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let categorie = RwSignal::new("benevole".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        nom.set(String::new());
        prenom.set(String::new());
        version.update(|v| *v += 1);
    }));
    let ajouter = move || {
        let b = NouvelAdulteBody {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            categorie: categorie.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().honorabilite_ajouter_adulte(&b).await?;
            Ok("Ajouté au suivi.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="ho-ajout">
            <h2 id="ho-ajout" class="vs-section-titre">"Ajouter un adulte sans compte"</h2>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); ajouter(); }>
                <ChampTexte id="ho-nom" libelle="Nom" valeur=nom/>
                <ChampTexte id="ho-prenom" libelle="Prénom" valeur=prenom/>
                <Selection id="ho-categorie" libelle="Qualité" valeur=categorie options=options(&CATEGORIES)/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Reglage() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lu = LocalResource::new(move || {
        version.get();
        async { session::client().honorabilite_reglage().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="ho-reglage">
            <h2 id="ho-reglage" class="vs-section-titre">"Réglages"</h2>
            {move || match lu.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormReglage r=r version=version/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormReglage(r: ReglageHonorabiliteDto, version: RwSignal<u32>) -> impl IntoView {
    let mois = RwSignal::new(r.validite_mois.to_string());
    let jours = RwSignal::new(r.preavis_jours.to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let enregistrer = move || {
        let (Ok(validite_mois), Ok(preavis_jours)) = (
            mois.get_untracked().trim().parse(),
            jours.get_untracked().trim().parse(),
        ) else {
            return ecriture
                .erreur
                .set(Some("Indiquez des nombres entiers.".into()));
        };
        let r = ReglageHonorabiliteDto {
            validite_mois,
            preavis_jours,
        };
        ecriture.lancer(async move {
            session::client().honorabilite_regler(&r).await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
            <ChampTexte id="ho-mois" libelle="Durée de validité d'une vérification, en mois (12 au plus)" valeur=mois inputmode="numeric"/>
            <ChampTexte id="ho-jours" libelle="Alerte avant l'échéance, en jours" valeur=jours inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
        <RetourEcriture ecriture=ecriture/>
    }
}
