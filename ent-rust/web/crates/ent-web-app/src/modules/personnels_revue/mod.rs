//! Revue des accès du personnel et tableau de qualité (socle 6, lots P10 et P11g, PRS-100 et PRS-103) :
//! `/web/personnels/revue-acces`. Réservé à qui détient `acces.revue` (administration, direction) ; le serveur reste
//! l'autorité (hiérarchie de fermeture, jamais soi-même, jamais le dernier administrateur, constat disparu pour
//! « corrigé »). L'écran ne calcule aucun constat : il affiche ceux que le serveur a figés à l'ouverture.

pub mod modele;

use ent_types::personnels_revue::{LigneRevueDto, RevueAccesDto, RevueAccesResumeDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, Statistique, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    decisions_proposees, libelle_bouton_decision, libelle_constat, libelle_decision, peut_clore,
    phrase_ligne, phrases_temporaires, progression, revue_close, ton_decision, tuiles,
};

#[component]
pub fn PageRevueAcces() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Revue des accès du personnel"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Revue des accès du personnel".to_string()
            sous_titre="Vérifier qui a encore accès, et pourquoi.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            // Tant que le moteur n'a pas répondu, rien n'est proposé ; le serveur refuserait de toute façon.
            Some(Ok(_)) if !moteur.get().peut_revoir_acces() => {
                view! { <AccesRefuse message="La revue des accès est réservée à l'administration et à la direction."/> }.into_any()
            }
            Some(Ok(_)) => view! {
                <Qualite/>
                <HorsDroitCommun/>
                <Revues/>
            }
            .into_any(),
        }}
    }
}

#[component]
fn Qualite() -> impl IntoView {
    let q = LocalResource::new(|| async { session::client().personnels_qualite().await });
    view! {
        <section class="rva-section" aria-labelledby="rva-qualite">
            <h2 id="rva-qualite" class="vs-section-titre">"Qualité des personnels"</h2>
            {move || match q.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du tableau de qualité…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| q.refetch())/> }.into_any(),
                Some(Ok(d)) => view! {
                    <ul class="rva-tuiles">
                        {tuiles(&d).into_iter().map(|t| view! {
                            <li class="rva-tuile">
                                <Statistique libelle=t.libelle valeur=Signal::derive(move || t.valeur.to_string()) ton=t.ton/>
                                <p class="texte-attenue">{t.aide}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// R-P23 : visites et accès de secours encore ouverts. Rien à décider ici : ils se ferment seuls, ou depuis leur page.
#[component]
fn HorsDroitCommun() -> impl IntoView {
    let ouverts = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>((c.visites().await?, c.secours_ouverts().await?))
    });
    view! {
        <section class="rva-section" aria-labelledby="rva-temporaires">
            <h2 id="rva-temporaires" class="vs-section-titre">"Visites et accès de secours ouverts"</h2>
            {move || match ouverts.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ouverts.refetch())/> }.into_any(),
                Some(Ok((visites, secours))) => {
                    let l = phrases_temporaires(&visites, &secours);
                    if l.is_empty() {
                        view! { <p class="texte-attenue">"Aucun."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="rva-revues">
                                {l.into_iter().map(|(phrase, lien)| view! {
                                    <li class="rva-revue"><span>{phrase}</span><a href=lien>"Voir"</a></li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn Revues() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().revues_acces().await });
    // Revue affichée en détail ; changer de revue ou écrire recharge le détail.
    let choisie = RwSignal::new(None::<Uuid>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        liste.refetch();
    }));
    let ouvrir = move |_| {
        ecriture.lancer(async move {
            let r = session::client().ouvrir_revue_acces().await?;
            choisie.set(Some(r.id));
            Ok("Revue ouverte : les constats sont figés à ce jour.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rva-section" aria-labelledby="rva-revues">
            <h2 id="rva-revues" class="vs-section-titre">"Revues"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des revues…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let ouverte = l.iter().find(|r| r.close_le.is_none()).map(|r| r.id);
                    if choisie.get_untracked().is_none() {
                        choisie.set(ouverte.or_else(|| l.first().map(|r| r.id)));
                    }
                    view! {
                        <div class="rva-actions">
                            <Bouton
                                variante=Variante::Primaire
                                desactive=ouverte.is_some()
                                on_click=Callback::new(ouvrir)
                            >
                                "Ouvrir une revue"
                            </Bouton>
                            {ouverte.is_some().then(|| view! {
                                <span class="texte-attenue">"Une revue est déjà ouverte : la clore avant d'en ouvrir une autre."</span>
                            })}
                        </div>
                        {if l.is_empty() {
                            view! { <EtatVide titre="Aucune revue" message="Ouvrez une revue pour examiner les accès un par un."/> }.into_any()
                        } else {
                            view! { <ListeRevues liste=l choisie=choisie/> }.into_any()
                        }}
                    }
                    .into_any()
                }
            }}
        </section>
        {move || choisie.get().map(|id| view! { <Detail id=id version=version ecriture=ecriture/> })}
    }
}

#[component]
fn ListeRevues(liste: Vec<RevueAccesResumeDto>, choisie: RwSignal<Option<Uuid>>) -> impl IntoView {
    view! {
        <ul class="rva-revues">
            {liste.into_iter().map(|r| {
                let id = r.id;
                let etat = if r.close_le.is_some() { "Close" } else { "Ouverte" };
                let ton = if r.close_le.is_some() { ent_web_ui::TonEtat::Neutre } else { ent_web_ui::TonEtat::Info };
                let libelle = format!("Revue du {} : {} accès sur {} décidés", r.ouverte_le.format("%d/%m/%Y"), r.decidees, r.total);
                let pour_voir = libelle.clone();
                view! {
                    <li class="rva-revue">
                        <span>{libelle}</span>
                        <Badge libelle=etat ton=ton/>
                        <Bouton
                            variante=Variante::Discret
                            taille=Taille::Compacte
                            libelle_accessible=format!("Voir : {pour_voir}")
                            desactive=Signal::derive(move || choisie.get() == Some(id))
                            on_click=Callback::new(move |_| choisie.set(Some(id)))
                        >
                            "Voir"
                        </Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Detail(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let revue = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().revue_acces(id).await }
    });
    // Décision à confirmer (fermer un accès est la seule décision lourde).
    let a_fermer = RwSignal::new(None::<(Uuid, String)>);
    let ouvert_fermeture = RwSignal::new(false);
    let decider = Callback::new(
        move |(ligne, decision, nom): (Uuid, &'static str, String)| {
            if decision == "ferme" {
                a_fermer.set(Some((ligne, nom)));
                ouvert_fermeture.set(true);
            } else {
                ecriture.lancer(async move {
                    session::client()
                        .decider_ligne_revue(id, ligne, decision)
                        .await?;
                    Ok(format!(
                        "{nom} : {}.",
                        libelle_decision(Some(decision)).to_lowercase()
                    ))
                });
            }
        },
    );
    let confirmer_fermeture = Callback::new(move |_| {
        if let Some((ligne, nom)) = a_fermer.get_untracked() {
            ecriture.lancer(async move {
                session::client()
                    .decider_ligne_revue(id, ligne, "ferme")
                    .await?;
                Ok(format!("Accès de {nom} fermé."))
            });
        }
    });
    let message = Signal::derive(move || match a_fermer.get() {
        Some((_, nom)) => {
            format!("Fermer l'accès de {nom} ? Ses sessions sont révoquées immédiatement.")
        }
        None => String::new(),
    });
    let clore = move |_| {
        ecriture.lancer(async move {
            session::client().clore_revue_acces(id).await?;
            Ok("Revue close.".to_string())
        });
    };
    view! {
        <section class="rva-section" aria-labelledby="rva-detail">
            <h2 id="rva-detail" class="vs-section-titre">"Accès à examiner"</h2>
            {move || match revue.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la revue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| revue.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <CorpsRevue revue=r decider=decider clore=Callback::new(clore)/> }.into_any(),
            }}
        </section>
        <ConfirmationDetaillee
            ouvert=ouvert_fermeture
            id="rva-fermer"
            titre="Fermer l'accès"
            message=message
            libelle_confirmer="Fermer l'accès"
            danger=true
            on_confirmer=confirmer_fermeture
        />
    }
}

#[component]
fn CorpsRevue(
    revue: RevueAccesDto,
    decider: Callback<(Uuid, &'static str, String)>,
    clore: Callback<()>,
) -> impl IntoView {
    let close = revue_close(&revue);
    let progression_texte = progression(&revue);
    let peut = peut_clore(&revue);
    let lignes = revue.lignes.clone();
    view! {
        <p class="texte-attenue" role="status">{progression_texte}</p>
        {if lignes.is_empty() {
            view! { <EtatVide titre="Aucun accès" message="Aucun accès de personnel n'était ouvert à l'ouverture de la revue."/> }.into_any()
        } else {
            view! {
                <ul class="rva-lignes">
                    {lignes.into_iter().map(|l| view! { <LigneRevue ligne=l close=close decider=decider/> }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(!close).then(|| view! {
            <div class="rva-actions">
                <Bouton variante=Variante::Primaire desactive=!peut on_click=clore>"Clore la revue"</Bouton>
                {(!peut).then(|| view! { <span class="texte-attenue">"Décidez chaque accès avant de clore."</span> })}
            </div>
        })}
    }
}

#[component]
fn LigneRevue(
    ligne: LigneRevueDto,
    close: bool,
    decider: Callback<(Uuid, &'static str, String)>,
) -> impl IntoView {
    let nom = ligne
        .nom
        .clone()
        .unwrap_or_else(|| "Personne sans nom".into());
    let phrase = phrase_ligne(&ligne);
    let id = ligne.id;
    let decision = ligne.decision.clone();
    let proposees = if close {
        Vec::new()
    } else {
        decisions_proposees(&ligne)
    };
    view! {
        <li class="rva-ligne" aria-label=phrase>
            <div class="rva-ligne__tete">
                <strong>{nom.clone()}</strong>
                <span class="texte-attenue">{ligne.role.clone()}</span>
                <Badge libelle=libelle_decision(decision.as_deref()) ton=ton_decision(decision.as_deref())/>
            </div>
            {if ligne.constats.is_empty() {
                view! { <p class="texte-attenue">"Aucun constat."</p> }.into_any()
            } else {
                view! {
                    <ul class="rva-constats">
                        {ligne.constats.iter().map(|c| view! { <li>{libelle_constat(c)}</li> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {(!proposees.is_empty()).then(|| view! {
                <div class="rva-ligne__actions">
                    {proposees.into_iter().map(|d| {
                        let nom = nom.clone();
                        let variante = if d == "ferme" { Variante::Danger } else { Variante::Secondaire };
                        view! {
                            <Bouton
                                variante=variante
                                taille=Taille::Compacte
                                libelle_accessible=format!("{} : {}", libelle_bouton_decision(d), nom)
                                on_click=Callback::new({
                                    let nom = nom.clone();
                                    move |_| decider.run((id, d, nom.clone()))
                                })
                            >
                                {libelle_bouton_decision(d)}
                            </Bouton>
                        }
                    }).collect_view()}
                </div>
            })}
        </li>
    }
}
