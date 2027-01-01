//! **Internat de mon enfant** (socle 41, lot I3) : annoncer une absence d'internat, demander une sortie, suivre les
//! demandes, voir les correspondants et les tiers autorisés. Page `/web/famille/internat`.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/eleves/{id}/absences|sorties|correspondants|tiers`, `POST
//! /internat/absences|sorties` et leurs annulations. Le serveur ne répond que pour un enfant au lien actif, rend le motif
//! d'un refus écrit par un CPE ou la direction, et jamais l'identité d'un titulaire qui s'oppose. Une sortie avec une
//! personne qui récupère, une opposition, un correspondant ou un tiers se règlent avec l'établissement.

use ent_types::internat_sorties::{AccordTitulaireDto, OppositionDto};
use ent_types::internat_vie::ReponseGroupeDto;
use ent_web_api::{ApiError, Enfant};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::AUTORISATIONS;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

use super::confirme::BoutonConfirme;
use super::modele_demandes::{
    libelle_statut_absence, libelle_statut_sortie, libelle_type_sortie, quand, ton_statut,
};
use super::modele_famille::{
    composer_absence, composer_sortie, composer_voeux, est_non_interne, jours_correspondant,
    libelle_statut_correspondant, libelle_statut_tiers, message_refus_famille,
    personnes_qui_recuperent, resume_tiers, TYPES_SORTIE_FAMILLE,
};
use super::modele_groupes::{
    libelle_etat_participant as libelle_etat_groupe, ton_etat_participant as ton_etat_groupe,
};

#[component]
pub fn PageInternatFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        <Title text="Internat de mon enfant"/>
        <EnTetePage
            surtitre="Famille".to_string()
            titre="Internat de mon enfant".to_string()
            sous_titre="Annoncer une absence, demander une sortie, suivre les réponses de l'établissement.".to_string()
        />
        {move || match enfants.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ContenuFamille enfants=l/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuFamille(enfants: Vec<Enfant>) -> impl IntoView {
    let choix = RwSignal::new(
        enfants
            .first()
            .map(|e| e.id.to_string())
            .unwrap_or_default(),
    );
    let options: Vec<(String, String)> = enfants
        .iter()
        .map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom)))
        .collect();
    let plusieurs = enfants.len() > 1;
    view! {
        {plusieurs.then(|| view! { <Selection id="fa-enfant" libelle="Enfant" valeur=choix options=options/> })}
        {move || match Uuid::parse_str(&choix.get()) {
            Ok(id) => view! { <DossierEnfant eleve=id/> }.into_any(),
            Err(_) => view! { <p class="texte-attenue">"Choisissez un enfant."</p> }.into_any(),
        }}
    }
}

fn refus_lisible(e: ApiError) -> ApiError {
    match e {
        ApiError::Invalide(m) => ApiError::Invalide(message_refus_famille(&m)),
        ApiError::Conflit(m) => ApiError::Conflit(message_refus_famille(&m)),
        autre => autre,
    }
}

/// La fiche de l'enfant dit son régime (pas de formulaire s'il n'est pas interne) et ses titulaires.
#[component]
fn DossierEnfant(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_dossier(eleve).await });
    view! {
        {move || match fiche.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(r) => {
                let f = r.ok();
                let interne = !f.as_ref().is_some_and(|f| est_non_interne(f.regime.as_deref()));
                let titulaires: Vec<(Uuid, String)> = f
                    .map(|f| {
                        f.responsables
                            .into_iter()
                            .filter(|r| r.actif && r.autorite_parentale)
                            .map(|r| (r.personne.id, format!("{} {}", r.personne.prenom.unwrap_or_default(), r.personne.nom)))
                            .collect()
                    })
                    .unwrap_or_default();
                view! {
                    {(!interne).then(|| view! {
                        <Alerte niveau=Niveau::Info titre="Votre enfant n'est pas interne : il n'y a pas d'absence ni de sortie d'internat à demander.".to_string()/>
                    })}
                    {interne.then(|| view! { <Planning eleve=eleve/> })}
                    <BilansSemaine eleve=eleve/>
                    <Absences eleve=eleve interne=interne titulaires=titulaires/>
                    <Sorties eleve=eleve interne=interne/>
                    <SortiesGroupe eleve=eleve/>
                    <Personnes eleve=eleve/>
                    {interne.then(|| view! { <Voeux eleve=eleve/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Absences(eleve: Uuid, interne: bool, titulaires: Vec<(Uuid, String)>) -> impl IntoView {
    let titulaires = StoredValue::new(titulaires);
    let qui = RwSignal::new(String::new());
    let correspondants = LocalResource::new(move || async move {
        session::client().internat_correspondants_eleve(eleve).await
    });
    let tiers =
        LocalResource::new(
            move || async move { session::client().internat_tiers_eleve(eleve).await },
        );
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_absences_eleve(eleve).await }
    });
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        motif.set(String::new());
        version.update(|v| *v += 1);
    }));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_absence(
            eleve,
            &du.get_untracked(),
            &au.get_untracked(),
            &motif.get_untracked(),
            &qui.get_untracked(),
            aujourdhui(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let a = session::client()
                        .internat_annoncer_absence(&s)
                        .await
                        .map_err(refus_lisible)?;
                    Ok(format!(
                        "Absence annoncée : {}.",
                        libelle_statut_absence(&a.statut).to_lowercase()
                    ))
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="fa-abs">
            <h2 id="fa-abs">"Absences d'internat"</h2>
            {interne.then(|| view! {
            <form on:submit=envoyer novalidate=true>
                <ChampTexte id="fa-du" libelle="Première nuit sans internat" valeur=du genre="date" requis=true/>
                <ChampTexte id="fa-au" libelle="Dernière nuit" valeur=au genre="date" requis=true/>
                <ZoneTexte id="fa-motif" libelle="Motif court (facultatif, exigé pour une nuit passée)" valeur=motif
                    aide="Aucune information de santé."/>
                {move || {
                    let options = personnes_qui_recuperent(
                        &titulaires.get_value(),
                        &tiers.get().and_then(Result::ok).unwrap_or_default(),
                        &correspondants.get().and_then(Result::ok).unwrap_or_default(),
                    );
                    view! { <Selection id="fa-qui" libelle="Qui vient chercher votre enfant ?" valeur=qui options=options/> }
                }}
                <p class="texte-attenue">"À indiquer pour un élève mineur, sauf s'il part seul avec l'autorisation annuelle de la famille."</p>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Annoncer l'absence"
                </Bouton>
            </form>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune absence annoncée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            let annulable = matches!(a.statut.as_str(), "demandee" | "annoncee" | "acceptee");
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("Du {} au {}", a.du_nuit.format("%d/%m/%Y"), a.au_nuit.format("%d/%m/%Y"))}</span>
                                        <span class="ui-liste__detail"><Badge libelle=libelle_statut_absence(&a.statut) ton=ton_statut(&a.statut)/></span>
                                        {a.motif_refus_texte.clone().map(|m| view! { <span class="ui-liste__detail">{format!("Motif : {m}")}</span> })}
                                        {a.opposition.then(|| view! { <span class="ui-liste__detail">"Un titulaire s'oppose : la direction tranche."</span> })}
                                    </div>
                                    {(annulable && !a.opposition).then(|| view! {
                                        <div class="ui-liste__actions">
                                            <BoutonConfirme id=format!("fa-op-{id}") libelle="M'y opposer" titre="Vous opposer à cette absence" danger=true
                                                message="Si l'autre titulaire a annoncé cette absence, la direction tranchera : le plus restrictif l'emporte d'ici là. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_opposer_absence(id, &OppositionDto::default()).await?;
                                                    Ok("Opposition enregistrée : la direction tranchera.".to_string())
                                                }))/>
                                        </div>
                                    })}
                                    {annulable.then(|| view! {
                                        <div class="ui-liste__actions">
                                            <BoutonConfirme id=format!("fa-an-{id}") libelle="Annuler" titre="Annuler l'absence" danger=true
                                                message="L'absence annoncée sera annulée. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_annuler_absence(id).await?;
                                                    Ok("Absence annulée.".to_string())
                                                }))/>
                                        </div>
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

#[component]
fn Sorties(eleve: Uuid, interne: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_sorties_eleve(eleve).await }
    });
    let genre = RwSignal::new("mercredi".to_string());
    let (d1, h1, d2, h2) = (
        RwSignal::new(String::new()),
        RwSignal::new("14:00".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("18:00".to_string()),
    );
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let types: Vec<(String, String)> = TYPES_SORTIE_FAMILLE
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_sortie(
            eleve,
            &genre.get_untracked(),
            &d1.get_untracked(),
            &h1.get_untracked(),
            &d2.get_untracked(),
            &h2.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(s) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .internat_demander_sortie(&s)
                        .await
                        .map_err(refus_lisible)?;
                    Ok("Sortie demandée : l'établissement répondra.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="fa-sor">
            <h2 id="fa-sor">"Sorties"</h2>
            {interne.then(|| view! {
            <p><a href=AUTORISATIONS>"Signer les autorisations de sortie"</a></p>
            <p class="texte-attenue">"La demande est pour une sortie seule. Pour une personne qui vient chercher votre enfant, contactez l'établissement."</p>
            <form on:submit=envoyer novalidate=true>
                <Selection id="fa-type" libelle="Type de sortie" valeur=genre options=types/>
                <ChampTexte id="fa-sd" libelle="Départ : date" valeur=d1 genre="date" requis=true/>
                <ChampTexte id="fa-sh" libelle="Départ : heure (HH:MM)" valeur=h1 requis=true/>
                <ChampTexte id="fa-rd" libelle="Retour : date" valeur=d2 genre="date" requis=true/>
                <ChampTexte id="fa-rh" libelle="Retour : heure (HH:MM)" valeur=h2 requis=true/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton soumettre=true variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Demander la sortie"
                </Bouton>
            </form>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune sortie demandée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            let annulable = matches!(s.statut.as_str(), "demandee" | "autorisee");
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{libelle_type_sortie(&s.type_code)}</span>
                                        <span class="ui-liste__detail">{format!("Du {} au {}", quand(s.debut), quand(s.fin_ajustee))}</span>
                                        <span class="ui-liste__detail"><Badge libelle=libelle_statut_sortie(&s.statut) ton=ton_statut(&s.statut)/></span>
                                        {s.motif_refus_texte.clone().map(|m| view! { <span class="ui-liste__detail">{format!("Motif : {m}")}</span> })}
                                        {s.opposition.then(|| view! { <span class="ui-liste__detail">"Un titulaire s'oppose : la direction tranche."</span> })}
                                    </div>
                                    {(s.statut == "demandee" && !s.accord_titulaire).then(|| view! {
                                        <div class="ui-liste__actions" role="group" aria-label="Votre réponse">
                                            <BoutonConfirme id=format!("fa-ok-{id}") libelle="Donner mon accord" titre="Donner votre accord"
                                                message="Votre enfant pourra sortir aux dates demandées si l'établissement l'autorise. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_repondre_sortie(id, &AccordTitulaireDto { accord: true, motif_texte: None, avec_personne_id: None }).await?;
                                                    Ok("Accord donné.".to_string())
                                                }))/>
                                            <BoutonConfirme id=format!("fa-ko-{id}") libelle="Refuser" titre="Refuser la sortie" danger=true
                                                message="La sortie ne sera pas autorisée. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_repondre_sortie(id, &AccordTitulaireDto { accord: false, motif_texte: None, avec_personne_id: None }).await?;
                                                    Ok("Refus enregistré.".to_string())
                                                }))/>
                                        </div>
                                    })}
                                    {(annulable && !s.opposition).then(|| view! {
                                        <div class="ui-liste__actions">
                                            <BoutonConfirme id=format!("fa-ops-{id}") libelle="M'y opposer" titre="Vous opposer à cette sortie" danger=true
                                                message="La direction tranchera : le plus restrictif l'emporte d'ici là. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_opposer_sortie(id, &OppositionDto::default()).await?;
                                                    Ok("Opposition enregistrée : la direction tranchera.".to_string())
                                                }))/>
                                        </div>
                                    })}
                                    {annulable.then(|| view! {
                                        <div class="ui-liste__actions">
                                            <BoutonConfirme id=format!("fa-ans-{id}") libelle="Annuler" titre="Annuler la sortie" danger=true
                                                message="La sortie sera annulée. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_annuler_sortie(id).await?;
                                                    Ok("Sortie annulée.".to_string())
                                                }))/>
                                        </div>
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

/// Correspondants et tiers autorisés : lecture. Les poser ou les lever se règle avec l'établissement.
#[component]
fn Personnes(eleve: Uuid) -> impl IntoView {
    let corr = LocalResource::new(move || async move {
        session::client().internat_correspondants_eleve(eleve).await
    });
    let tiers =
        LocalResource::new(
            move || async move { session::client().internat_tiers_eleve(eleve).await },
        );
    view! {
        <section class="classe-section" aria-labelledby="fa-per">
            <h2 id="fa-per">"Correspondants et personnes autorisées"</h2>
            <h3>"Correspondants"</h3>
            {move || match corr.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| corr.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun correspondant."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} {}", c.prenom, c.nom)}</span>
                                    <span class="ui-liste__detail">{jours_correspondant(&c)}</span>
                                    <span class="ui-liste__detail">{libelle_statut_correspondant(&c.statut)}</span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Personnes autorisées à récupérer"</h3>
            {move || match tiers.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tiers.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune personne autorisée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|t| {
                            let r = resume_tiers(&t);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {}", t.prenom, t.nom)}</span>
                                        <span class="ui-liste__detail">{r}</span>
                                        <span class="ui-liste__detail">{libelle_statut_tiers(&t.statut)}</span>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Sorties de groupe de l'enfant : la famille ne voit que son enfant, jamais les autres participants. Une réponse
/// (accord ou refus) se donne tant que le serveur l'attend (`peut_repondre`).
/// INT-200 : ce qui est prévu pour les soirs à venir (études, activités), sans nom d'un autre élève.
#[component]
fn Planning(eleve: Uuid) -> impl IntoView {
    let planning = LocalResource::new(move || async move {
        session::client().internat_planning_eleve(eleve).await
    });
    view! {
        <section class="classe-section" aria-label="Planning du soir">
            <h2>"Études et activités à venir"</h2>
            {move || match planning.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| planning.refetch())/> }.into_any(),
                Some(Ok(p)) if p.etudes_et_activites.is_empty() => view! { <p class="texte-attenue">"Rien de prévu pour le moment."</p> }.into_any(),
                Some(Ok(p)) => view! {
                    <ul class="ui-liste">
                        {p.etudes_et_activites.into_iter().map(|t| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{t.libelle.clone()}</span>
                                    <span class="ui-liste__detail">{format!("{} · {}", quand(t.debut), t.lieu.clone().unwrap_or_default())}</span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Les bilans de la semaine publiés par l'internat (nuits, retards, sorties prévues et faits relus).
#[component]
fn BilansSemaine(eleve: Uuid) -> impl IntoView {
    let bilans = LocalResource::new(move || async move {
        session::client().internat_bilans_famille(eleve).await
    });
    view! {
        <section class="classe-section" aria-labelledby="fa-bilans">
            <h2 id="fa-bilans">"Bilans de la semaine"</h2>
            {move || match bilans.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilans.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bilan publié pour le moment."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|b| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("Semaine du {}", b.semaine_du.format("%d/%m/%Y"))}</span>
                                    {b.lignes.into_iter().map(|x| view! { <span class="ui-liste__detail">{x.texte}</span> }).collect_view()}
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SortiesGroupe(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_groupes_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="fa-grp">
            <h2 id="fa-grp">"Sorties de groupe"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune sortie de groupe."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|g| {
                            let (sortie, enfant) = (g.sortie_id, g.eleve_id);
                            let repondre = g.peut_repondre;
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{g.titre.clone()}</span>
                                        <span class="ui-liste__detail">{format!("{} · du {} au {}", g.lieu, quand(g.debut), quand(g.fin))}</span>
                                        <span class="ui-liste__detail"><Badge libelle=libelle_etat_groupe(&g.etat) ton=ton_etat_groupe(&g.etat)/></span>
                                    </div>
                                    {repondre.then(|| view! {
                                        <div class="ui-liste__actions" role="group" aria-label="Votre réponse">
                                            <BoutonConfirme id=format!("fa-gok-{sortie}") libelle="Donner mon accord" titre="Donner votre accord"
                                                message="Votre enfant pourra participer à cette sortie. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_repondre_groupe(sortie, enfant, &ReponseGroupeDto { accord: true }).await?;
                                                    Ok("Accord donné.".to_string())
                                                }))/>
                                            <BoutonConfirme id=format!("fa-gko-{sortie}") libelle="Refuser" titre="Refuser la sortie" danger=true
                                                message="Votre enfant ne participera pas à cette sortie. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_repondre_groupe(sortie, enfant, &ReponseGroupeDto { accord: false }).await?;
                                                    Ok("Refus enregistré.".to_string())
                                                }))/>
                                        </div>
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

/// Vœux de cohabitation de l'enfant pour une année : trois camarades de classe au plus, avec prénom et nom seulement.
/// Le serveur ne propose que des camarades internes de la même classe et refuse tout autre choix.
#[component]
fn Voeux(eleve: Uuid) -> impl IntoView {
    // Les années viennent de la réponse des vœux : le référentiel des années est réservé au personnel.
    let annees = LocalResource::new(move || async move {
        session::client().internat_voeux_famille(None, eleve).await
    });
    view! {
        <section class="classe-section" aria-labelledby="fa-voeux">
            <h2 id="fa-voeux">"Vœux de cohabitation"</h2>
            <p class="texte-attenue">"Choisissez jusqu'à trois camarades de classe avec qui votre enfant aimerait partager sa chambre. C'est un souhait : l'internat décide de la répartition."</p>
            {move || match annees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let defaut = v.annee_id.map(|a| a.to_string()).unwrap_or_default();
                    let choix = RwSignal::new(defaut);
                    let options: Vec<(String, String)> = v.annees.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect();
                    view! {
                        <Selection id="fa-voeux-annee" libelle="Année" valeur=choix options=options/>
                        {move || match Uuid::parse_str(&choix.get()) {
                            Ok(annee) => view! { <VoeuxAnnee annee=annee eleve=eleve/> }.into_any(),
                            Err(_) => view! { <p class="texte-attenue">"Choisissez une année."</p> }.into_any(),
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn VoeuxAnnee(annee: Uuid, eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .internat_voeux_famille(Some(annee), eleve)
                .await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        {move || match vue.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des camarades…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(v)) if v.camarades.is_empty() => view! { <p class="texte-attenue">"Aucun camarade de classe interne à proposer."</p> }.into_any(),
            Some(Ok(v)) => {
                let mut options: Vec<(String, String)> = vec![(String::new(), "Aucun".to_string())];
                options.extend(v.camarades.iter().map(|c| (c.eleve_id.to_string(), format!("{} {}", c.prenom, c.nom))));
                let init = |i: usize| v.choisis.get(i).map(|u| u.to_string()).unwrap_or_default();
                let (c1, c2, c3) = (RwSignal::new(init(0)), RwSignal::new(init(1)), RwSignal::new(init(2)));
                view! {
                    <Selection id="fa-voeu-1" libelle="Premier choix" valeur=c1 options=options.clone()/>
                    <Selection id="fa-voeu-2" libelle="Deuxième choix" valeur=c2 options=options.clone()/>
                    <Selection id="fa-voeu-3" libelle="Troisième choix" valeur=c3 options=options/>
                    <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| {
                            match composer_voeux(annee, eleve, &[c1.get(), c2.get(), c3.get()]) {
                                Ok(saisie) => ecriture.lancer(async move {
                                    session::client().internat_saisir_voeux_famille(&saisie).await?;
                                    Ok("Vœux enregistrés.".to_string())
                                }),
                                Err(m) => ecriture.erreur.set(Some(m)),
                            }
                        })>"Enregistrer les vœux"</Bouton>
                }.into_any()
            }
        }}
        <RetourEcriture ecriture=ecriture/>
    }
}
