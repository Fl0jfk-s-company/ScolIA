//! Écran « Commensaux et préférences » (lot R7) : totaux des préférences non médicales, fiches des convives qui ne
//! sont pas élèves, leurs repas et l'export pour la comptabilité.

use chrono::{Duration, NaiveDate};
use ent_web_api::repas_gestion::{CommensalDto, CommensalSaisieDto};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::{libelle, lire_date, options};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_longue};

fn non_vide(s: String) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

#[component]
pub fn PageCommensauxRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Commensaux et préférences"/>
        <EnTetePage surtitre="Restauration".to_string() titre="Commensaux et préférences".to_string()
            sous_titre="Les convives qui ne sont pas élèves, et les choix alimentaires non médicaux des familles.".to_string()/>
        {move || {
            let droits = moteur.get();
            if !droits.peut_scanner_repas() {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la restauration."/> }.into_any();
            }
            // Au self sans la gestion : pointer les repas, sans les préférences des familles ni les fiches.
            if !droits.peut_gerer_repas() {
                return view! { <SectionRepas version=version/> }.into_any();
            }
            view! {
                <SectionPreferences/>
                <SectionRepas version=version/>
                <SectionFiches version=version/>
            }.into_any()
        }}
    }
}

#[component]
fn SectionPreferences() -> impl IntoView {
    let vue = LocalResource::new(|| async { session::client().repas_preferences().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| vue.refetch()));
    view! {
        <section class="classe-section">
            <h2>"Préférences des élèves"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match vue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let actives = v.actives;
                    let totaux = v.totaux.iter().map(|(c, n)| format!("{} : {n}", libelle(c))).collect::<Vec<_>>().join(" · ");
                    view! {
                        <p>{totaux}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().repas_preferences_reglage(!actives).await?;
                            Ok(if actives { "Les familles ne peuvent plus déclarer de préférence." } else { "Les familles peuvent déclarer leurs préférences." }.to_string())
                        }))>{if actives { "Ne plus recueillir les préférences" } else { "Recueillir les préférences" }}</Bouton>
                        <ul class="ui-liste">
                            {v.eleves.into_iter().map(|e| view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {} ({})", e.prenom, e.nom, e.classe.clone().unwrap_or_default())}</span>
                                        <span class="ui-liste__detail">{e.codes.iter().map(|c| libelle(c).to_string()).collect::<Vec<_>>().join(", ")}</span>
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

#[component]
fn SectionRepas(version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    Effect::new(move |_| {
        du.set(aujourdhui().to_string());
        au.set((aujourdhui() + Duration::days(6)).to_string());
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let p = (lire_date(&du.get()).ok(), lire_date(&au.get()).ok());
        async move {
            match p {
                (Some(d), Some(a)) => session::client()
                    .repas_commensaux_repas(d, a)
                    .await
                    .map(Some),
                _ => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let exporter = Callback::new(move |_| {
        let (Ok(d), Ok(a)) = (
            lire_date(&du.get_untracked()),
            lire_date(&au.get_untracked()),
        ) else {
            return;
        };
        ecriture.lancer(async move {
            let octets = session::client().repas_commensaux_csv(d, a).await?;
            Ok(
                match enregistrer_telechargement(
                    &format!("commensaux-{d}-{a}.csv"),
                    "text/csv",
                    &octets,
                ) {
                    Ok(()) => "Fichier enregistré.".to_string(),
                    Err(e) => e,
                },
            )
        });
    });
    view! {
        <section class="classe-section">
            <h2>"Repas des commensaux"</h2>
            <ChampTexte id="com-du" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="com-au" libelle="Au" genre="date" valeur=au/>
            {move || moteur.get().peut_gerer_repas().then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=exporter>"Exporter (comptabilité, paie)"</Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun repas sur la période."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|r| {
                            let (id, servi) = (r.id, r.servi);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {}", r.prenom, r.nom)}</span>
                                        <span class="ui-liste__detail">{format!("{} · {}", date_longue(r.jour), r.service)}</span>
                                        {servi.then(|| view! { <Badge libelle="Servi".to_string() ton=TonEtat::Ok/> })}
                                        {(!servi).then(|| view! {
                                            <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().repas_commensal_servir(id).await?;
                                                Ok("Repas servi.".to_string())
                                            }))>"Servi"</Bouton>
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().repas_commensal_annuler(id).await?;
                                                Ok("Repas annulé.".to_string())
                                            }))>"Annuler"</Bouton>
                                        })}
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

#[component]
fn SectionFiches(version: RwSignal<u32>) -> impl IntoView {
    let fiches = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().repas_commensaux().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let qualite = RwSignal::new("intervenant".to_string());
    let employeur = RwSignal::new("autre".to_string());
    let tarif = RwSignal::new(String::new());
    let invitant = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        let debut = match lire_date(&du.get_untracked()) {
            Ok(d) => d,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        let fin: Option<NaiveDate> = lire_date(&au.get_untracked()).ok();
        erreur.set(None);
        let c = CommensalSaisieDto {
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            qualite: qualite.get_untracked(),
            qualite_employeur: Some(employeur.get_untracked()),
            categorie_tarif: non_vide(tarif.get_untracked()),
            service_invitant: non_vide(invitant.get_untracked()),
            du: debut,
            au: fin,
        };
        ecriture.lancer(async move {
            session::client().repas_commensal_creer(&c).await?;
            nom.set(String::new());
            prenom.set(String::new());
            Ok("Fiche créée.".to_string())
        });
    });
    view! {
        <section class="classe-section">
            <h2>"Fiches des commensaux"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match fiches.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiches.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| view! { <Fiche c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Nouvelle fiche"</h3>
            <ChampTexte id="fiche-nom" libelle="Nom" valeur=nom requis=true/>
            <ChampTexte id="fiche-prenom" libelle="Prénom" valeur=prenom/>
            <Selection id="fiche-qualite" libelle="Qualité" valeur=qualite
                options=options(&["personnel", "stagiaire", "intervenant", "invite", "eleve_externe"])/>
            <Selection id="fiche-employeur" libelle="Employeur" valeur=employeur
                options=options(&["salarie_organisme", "agent_public", "autre"])/>
            <ChampTexte id="fiche-tarif" libelle="Catégorie tarifaire" valeur=tarif/>
            <ChampTexte id="fiche-invitant" libelle="Service invitant ou convention" valeur=invitant/>
            <ChampTexte id="fiche-du" libelle="À partir du" genre="date" valeur=du
                erreur=Signal::derive(move || erreur.get())/>
            <ChampTexte id="fiche-au" libelle="Jusqu'au (obligatoire pour un invité)" genre="date" valeur=au/>
            <Bouton on_click=creer>"Créer la fiche"</Bouton>
        </section>
    }
}

#[component]
fn Fiche(c: CommensalDto, ecriture: Ecriture) -> impl IntoView {
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    let service = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let (id, actif) = (c.id, c.actif);
    let inscrire = Callback::new(move |_| {
        let (Ok(a), Ok(j)) = (
            Uuid::parse_str(service.get_untracked().trim()),
            lire_date(&jour.get_untracked()),
        ) else {
            return;
        };
        ecriture.lancer(async move {
            let n = session::client()
                .repas_commensal_reserver(id, a, &[j])
                .await?;
            Ok(format!("{n} repas inscrit(s)."))
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} {}", c.prenom, c.nom)}</span>
                <span class="ui-liste__detail">{format!("{}{}", libelle(&c.qualite), if actif { "" } else { " · désactivée" })}</span>
                {actif.then(|| view! {
                    <details>
                        <summary>"Inscrire un repas"</summary>
                        {move || match activites.get() {
                            Some(Ok(a)) => {
                                let mut o = vec![(String::new(), "Choisir un service".to_string())];
                                o.extend(a.iter().map(|a| (a.id.to_string(), a.libelle.clone())));
                                view! { <Selection id=format!("fiche-service-{id}") libelle="Service" valeur=service options=o/> }.into_any()
                            }
                            _ => view! { <Squelette lignes=1 libelle="Services…"/> }.into_any(),
                        }}
                        <ChampTexte id=format!("fiche-jour-{id}") libelle="Jour" genre="date" valeur=jour/>
                        <Bouton on_click=inscrire>"Inscrire"</Bouton>
                    </details>
                })}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().repas_commensal_actif(id, !actif).await?;
                    Ok(if actif { "Fiche désactivée." } else { "Fiche réactivée." }.to_string())
                }))>{if actif { "Désactiver" } else { "Réactiver" }}</Bouton>
            </div>
        </li>
    }
}
