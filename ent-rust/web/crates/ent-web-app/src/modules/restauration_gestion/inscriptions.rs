//! Écran « Inscriptions au repas » (lot R1) : qui est inscrit, les anomalies, l'inscription d'une classe, la
//! reconduction et les non-repas d'un élève.

use chrono::NaiveDate;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::{lire_date, resume_jours, JOURS};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PageInscriptionsRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Inscriptions au repas"/>
        <EnTetePage surtitre="Restauration".to_string() titre="Inscriptions au repas".to_string()
            sous_titre="Jours de repas des élèves, anomalies et non-repas.".to_string()/>
        {move || {
            if !moteur.get().peut_gerer_repas() {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la gestion de la restauration."/> }.into_any();
            }
            view! {
                <SectionDemandes version=version/>
                <SectionListe version=version/>
                <SectionClasse version=version/>
                <SectionReconduction version=version/>
                <SectionNonRepas/>
            }.into_any()
        }}
    }
}

/// RES-122 : les changements de jours demandés par les familles.
#[component]
fn SectionDemandes(version: RwSignal<u32>) -> impl IntoView {
    let demandes = LocalResource::new(|| async { session::client().repas_demandes_jours().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        demandes.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h2>"Demandes des familles"</h2>
                <ul class="ui-liste">
                    {l.into_iter().map(|d| {
                        let id = d.id;
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} {} {}", d.prenom, d.nom, d.classe.unwrap_or_default())}</span>
                                    <span class="ui-liste__detail">{format!("{} : {} à partir du {}", d.service, resume_jours(&d.jours), date_longue(d.a_partir_de))}</span>
                                </div>
                                <div class="fgc-actions">
                                    <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().repas_demande_jours_decider(id, true).await?;
                                        Ok("Jours de repas mis à jour.".to_string())
                                    }))>"Accepter"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().repas_demande_jours_decider(id, false).await?;
                                        Ok("Demande refusée, la famille est prévenue.".to_string())
                                    }))>"Refuser"</Bouton>
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn SectionListe(version: RwSignal<u32>) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    Effect::new(move |_| date.set(aujourdhui().to_string()));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let (d, c) = (lire_date(&date.get()).ok(), classe.get());
        async move {
            match d {
                Some(d) => session::client()
                    .repas_inscriptions(d, c.trim())
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section">
            <h2>"Inscriptions en cours"</h2>
            <ChampTexte id="insc-date" libelle="À la date du" genre="date" valeur=date/>
            <ChampTexte id="insc-classe" libelle="Classe (vide : toutes)" valeur=classe/>
            {move || match liste.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement des inscriptions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune inscription" message="Aucun élève inscrit à cette date."/> }.into_any(),
                Some(Ok(Some(l))) => {
                    let anomalies = l.iter().filter(|i| i.sans_payeur || i.parti).count();
                    view! {
                        {(anomalies > 0).then(|| view! {
                            <Alerte niveau=Niveau::Avertissement titre=format!("{anomalies} inscription(s) à vérifier (sans payeur ou élève parti).")/>
                        })}
                        <ul class="ui-liste">
                            {l.into_iter().map(|i| view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {} ({})", i.prenom, i.nom, i.classe.clone().unwrap_or_default())}</span>
                                        <span class="ui-liste__detail">{format!("{} : {} depuis le {}", i.service, resume_jours(&i.jours), date_longue(i.debut))}</span>
                                        {i.sans_payeur.then(|| view! { <Badge libelle="Sans payeur".to_string() ton=TonEtat::Avertissement/> })}
                                        {i.parti.then(|| view! { <Badge libelle="Élève parti".to_string() ton=TonEtat::Avertissement/> })}
                                    </div>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

fn texte_lot(apercu: bool, inscrits: usize, ecartes: &[String]) -> String {
    let debut = if apercu {
        format!("Aperçu : {inscrits} élève(s) seraient inscrits.")
    } else {
        format!("{inscrits} élève(s) inscrits.")
    };
    if ecartes.is_empty() {
        debut
    } else {
        format!("{debut} Laissés de côté : {}.", ecartes.join(" ; "))
    }
}

fn ecartes(l: &ent_web_api::repas_gestion::LotInscriptionDto) -> Vec<String> {
    l.eleves
        .iter()
        .filter_map(|e| {
            e.ecarte
                .as_ref()
                .map(|m| format!("{} {} ({m})", e.prenom, e.nom))
        })
        .take(20)
        .collect()
}

#[component]
fn SectionClasse(version: RwSignal<u32>) -> impl IntoView {
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    let classe = RwSignal::new(String::new());
    let service = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let jours: [RwSignal<bool>; 7] = std::array::from_fn(|i| RwSignal::new(i < 5));
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let envoyer = move |apercu: bool| {
        let Ok(activite) = Uuid::parse_str(service.get_untracked().trim()) else {
            erreur.set(Some("Choisissez un service.".to_string()));
            return;
        };
        let d = match lire_date(&debut.get_untracked()) {
            Ok(d) => d,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        let c = classe.get_untracked();
        let j: [bool; 7] = std::array::from_fn(|i| jours[i].get_untracked());
        ecriture.lancer(async move {
            let r = session::client()
                .repas_inscrire_classe(&c, activite, j, d, apercu)
                .await?;
            Ok(texte_lot(r.apercu, r.inscrits, &ecartes(&r)))
        });
    };
    view! {
        <section class="classe-section">
            <h2>"Inscrire une classe"</h2>
            <ChampTexte id="lot-classe" libelle="Classe" valeur=classe requis=true/>
            {move || match activites.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des services…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/> }.into_any(),
                Some(Ok(a)) => {
                    let mut o = vec![(String::new(), "Choisir un service".to_string())];
                    o.extend(a.iter().map(|a| (a.id.to_string(), a.libelle.clone())));
                    view! { <Selection id="lot-service" libelle="Service" valeur=service options=o/> }.into_any()
                }
            }}
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Jours"</legend>
                {JOURS.iter().enumerate().map(|(i, n)| view! { <Case id=format!("lot-jour-{i}") libelle=*n coche=jours[i]/> }).collect_view()}
            </fieldset>
            <ChampTexte id="lot-debut" libelle="À partir du" genre="date" valeur=debut
                erreur=Signal::derive(move || erreur.get())/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(true))>"Voir l'aperçu"</Bouton>
            <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| envoyer(false))>"Inscrire"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn SectionReconduction(version: RwSignal<u32>) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let envoyer = move |apercu: bool| {
        let dates: Result<Vec<NaiveDate>, &str> = [du, au, debut]
            .iter()
            .map(|s| lire_date(&s.get_untracked()))
            .collect();
        let Ok(d) = dates else {
            erreur.set(Some("Indiquez les trois dates.".to_string()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let r = session::client()
                .repas_reconduire(d[0], d[1], d[2], apercu)
                .await?;
            Ok(texte_lot(r.apercu, r.inscrits, &ecartes(&r)))
        });
    };
    view! {
        <section class="classe-section">
            <h2>"Reconduire à la rentrée"</h2>
            <p class="texte-attenue">"Reprend les inscriptions closes en fin d'année pour les élèves toujours présents."</p>
            <ChampTexte id="rec-du" libelle="Inscriptions terminées entre le" genre="date" valeur=du/>
            <ChampTexte id="rec-au" libelle="et le" genre="date" valeur=au/>
            <ChampTexte id="rec-debut" libelle="Reprise au" genre="date" valeur=debut
                erreur=Signal::derive(move || erreur.get())/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| envoyer(true))>"Voir l'aperçu"</Bouton>
            <Bouton en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| envoyer(false))>"Reconduire"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn SectionNonRepas() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="classe-section">
            <h2>"Non-repas d'un élève"</h2>
            <RechercheEleve id="nr-eleve" libelle="Nom de l'élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
            {move || eleve.get().map(|(id, nom)| view! { <NonRepasDe eleve=id nom=nom/> })}
        </section>
    }
}

#[component]
fn NonRepasDe(eleve: Uuid, nom: String) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        let d = aujourdhui();
        session::client()
            .repas_non_repas_eleve(
                eleve,
                d - chrono::Duration::days(7),
                d + chrono::Duration::days(90),
            )
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <h3>{nom}</h3>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun non-repas posé sur la période."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|n| {
                        let id = n.id;
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} · {}", date_longue(n.jour), n.service)}</span>
                                    <span class="ui-liste__detail">{crate::modules::restauration_reglages::modele::libelle_cause_non_repas(&n.cause)}</span>
                                    {n.annulable.then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().repas_non_repas_annuler(id).await?;
                                            Ok("Non-repas annulé : le repas est de nouveau compté.".to_string())
                                        }))>"Annuler ce non-repas"</Bouton>
                                    })}
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
