//! Page `/web/paie/conges-arrets` : IJSS, indemnité de congés payés, provision. Le serveur revérifie droits et règles.

use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{jours_en_milli, lire_date, phrase_indemnite, phrase_jours, pourcent_en_pm};
use crate::modules::paie_variables::modele::{euros, montant_en_centimes};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageCongesArrets() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Arrêts et congés payés"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Arrêts et congés payés".to_string()
            sous_titre="Relevés d'IJSS, indemnité de congés payés et provision de congés.".to_string()
        />
        {move || if droits.get().personnel && (moteur.get().peut_lire_calculs_paie() || moteur.get().peut_calculer_paie()) {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui lit ou lance les calculs de paie."/> }.into_any()
        }}
    }
}

fn invalide(m: &str) -> ApiError {
    ApiError::Invalide(m.into())
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    let employeurs = LocalResource::new(|| async { session::client().rh_employeurs().await });
    let salarie = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());

    // Arrêts
    let arrets = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_arrets(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let a_du = RwSignal::new(String::new());
    let a_au = RwSignal::new(String::new());
    let a_pro = RwSignal::new(false);
    let declarer = Callback::new(move |_| {
        let (s, d, a, p) = (
            salarie.get_untracked(),
            a_du.get_untracked(),
            a_au.get_untracked(),
            a_pro.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Début invalide (AAAA-MM-JJ)."))?;
            let a = lire_date(&a).ok_or_else(|| invalide("Fin invalide (AAAA-MM-JJ)."))?;
            session::client().paie_declarer_arret(s, d, a, p).await?;
            Ok("Arrêt déclaré.".to_string())
        });
    });

    // IJSS
    let ijss = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_ijss(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let subrogation = RwSignal::new(false);
    let saisir = Callback::new(move |_| {
        let (s, d, a, m, sub) = (
            salarie.get_untracked(),
            du.get_untracked(),
            au.get_untracked(),
            montant.get_untracked(),
            subrogation.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Début invalide (AAAA-MM-JJ)."))?;
            let a = lire_date(&a).ok_or_else(|| invalide("Fin invalide (AAAA-MM-JJ)."))?;
            let m = montant_en_centimes(&m)
                .ok_or_else(|| invalide("Montant invalide (exemple : 125,50)."))?;
            session::client().paie_saisir_ijss(s, d, a, m, sub).await?;
            Ok("Relevé d'IJSS enregistré.".to_string())
        });
    });
    let recu_le = RwSignal::new(String::new());

    // Indemnité de congés payés
    let indemnites = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_indemnites_conges(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let annee = RwSignal::new(String::new());
    let jours = RwSignal::new(String::new());
    let calculer = Callback::new(move |_| {
        let (s, a, j) = (
            salarie.get_untracked(),
            annee.get_untracked(),
            jours.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let a: i32 = a
                .trim()
                .parse()
                .map_err(|_| invalide("Année de référence invalide (exemple : 2025)."))?;
            let j = jours_en_milli(&j)
                .ok_or_else(|| invalide("Jours invalides (exemple : 5 ou 2,5)."))?;
            let i = session::client()
                .paie_calculer_indemnite_conges(s, a, j)
                .await?;
            Ok(phrase_indemnite(&i, euros))
        });
    });

    // Provision
    let provisions = LocalResource::new(move || {
        let _ = version.get();
        let e = employeur.get();
        async move {
            match e.parse::<Uuid>() {
                Ok(id) => session::client().paie_provisions_conges(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let date_prov = RwSignal::new(String::new());
    let taux = RwSignal::new(String::new());
    let provisionner = Callback::new(move |_| {
        let (e, d, t) = (
            employeur.get_untracked(),
            date_prov.get_untracked(),
            taux.get_untracked(),
        );
        ecriture.lancer(async move {
            let e: Uuid = e
                .parse()
                .map_err(|_| invalide("Choisissez un employeur."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Date invalide (AAAA-MM-JJ)."))?;
            let t = pourcent_en_pm(&t)
                .ok_or_else(|| invalide("Taux de charges invalide (exemple : 45)."))?;
            let p = session::client()
                .paie_calculer_provision_conges(e, d, t)
                .await?;
            Ok(format!(
                "Provision calculée : {} d'indemnités et {} de charges pour {} salarié(s).",
                euros(p.indemnites_centimes),
                euros(p.charges_centimes),
                p.nb_salaries
            ))
        });
    });

    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rh-section" aria-labelledby="cg-salarie">
            <h3 id="cg-salarie" class="vs-section-titre">"Salarié"</h3>
            {move || {
                let options: Vec<(String, String)> = match salaries.get() {
                    Some(Ok(l)) => l.iter().map(|s| (s.id.to_string(), format!("Matricule {}", s.matricule))).collect(),
                    _ => Vec::new(),
                };
                view! { <Selection id="cg-s" libelle="Salarié concerné" valeur=salarie options=options requis=true/> }
            }}
        </section>
        <section class="rh-section" aria-labelledby="cg-arrets">
            <h3 id="cg-arrets" class="vs-section-titre">"Arrêts déclarés"</h3>
            <p class="texte-attenue">"Dates et origine seulement, aucune donnée médicale. Ils servent au maintien de salaire légal sur le bulletin (nature d'absence réglée sur « Maintien légal »). Sans arrêt déclaré ni relevé d'IJSS du mois, le calcul se bloque. Avec subrogation, le calcul se bloque aussi : traitement à confirmer par l'expert paie."</p>
            {move || match arrets.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des arrêts…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| arrets.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun arrêt" message="Aucun arrêt déclaré pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let annuler = Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().paie_annuler_arret(id).await?;
                                    Ok("Arrêt annulé.".to_string())
                                });
                            });
                            view! {
                                <li class="rh-carte">
                                    {format!("Du {} au {}{}{}", x.du.format("%d/%m/%Y"), x.au.format("%d/%m/%Y"),
                                        if x.professionnel { " · origine professionnelle" } else { "" },
                                        if x.annule { " · annulé" } else { "" })}
                                    {(!x.annule).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=annuler>"Annuler cet arrêt"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-a-du" libelle="Premier jour d'arrêt (AAAA-MM-JJ)" valeur=a_du requis=true/>
            <ChampTexte id="cg-a-au" libelle="Dernier jour d'arrêt (AAAA-MM-JJ)" valeur=a_au requis=true/>
            <Case id="cg-a-pro" libelle="Accident du travail ou maladie professionnelle (pas de carence)" coche=a_pro/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=declarer>"Déclarer l'arrêt"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-ijss">
            <h3 id="cg-ijss" class="vs-section-titre">"Indemnités journalières de la Sécurité sociale"</h3>
            <p class="texte-attenue">"Montant et dates du relevé uniquement : aucune donnée médicale. Jamais pour sa propre paie."</p>
            {move || match ijss.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des relevés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ijss.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun relevé" message="Aucun relevé d'IJSS pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let percue = x.percue_le;
                            let sub = x.subrogation;
                            let recevoir = Callback::new(move |_| {
                                let d = recu_le.get_untracked();
                                ecriture.lancer(async move {
                                    let d = lire_date(&d).ok_or_else(|| invalide("Date de réception invalide (AAAA-MM-JJ)."))?;
                                    session::client().paie_ijss_percue(id, d).await?;
                                    Ok("Réception des IJSS notée.".to_string())
                                });
                            });
                            view! {
                                <li class="rh-carte">
                                    {format!("Du {} au {} : {}", x.du.format("%d/%m/%Y"), x.au.format("%d/%m/%Y"), euros(x.montant_centimes))}
                                    {if sub { " · subrogation" } else { " · versées au salarié" }}
                                    {match percue {
                                        Some(d) => format!(" · reçues le {}", d.format("%d/%m/%Y")),
                                        None if sub => " · en attente de réception".to_string(),
                                        None => String::new(),
                                    }}
                                    {(sub && percue.is_none()).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=recevoir>"Noter la réception"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id="cg-recu" libelle="Date de réception (AAAA-MM-JJ), pour « Noter la réception »" valeur=recu_le/>
                }.into_any(),
            }}
            <ChampTexte id="cg-du" libelle="Début de l'arrêt indemnisé (AAAA-MM-JJ)" valeur=du requis=true/>
            <ChampTexte id="cg-au" libelle="Fin (AAAA-MM-JJ)" valeur=au requis=true/>
            <ChampTexte id="cg-montant" libelle="Montant des IJSS en euros" valeur=montant requis=true inputmode="decimal"/>
            <Case id="cg-sub" libelle="Subrogation : l'employeur perçoit les IJSS à la place du salarié" coche=subrogation/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=saisir>"Enregistrer le relevé"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-conges">
            <h3 id="cg-conges" class="vs-section-titre">"Indemnité de congés payés"</h3>
            <p class="texte-attenue">"Le plus favorable du maintien de salaire et du dixième de la rémunération de la période de référence (juin à mai). Les valeurs doivent être validées au référentiel ; à faire confirmer par l'expert paie."</p>
            {move || match indemnites.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des calculs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| indemnites.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun calcul" message="Aucune indemnité de congés calculée pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|i| view! {
                            <li class="rh-carte">
                                {format!("Période du {} au {} · {} : ", i.ref_debut.format("%d/%m/%Y"), i.ref_fin.format("%d/%m/%Y"), phrase_jours(i.jours_pris_milli))}
                                {phrase_indemnite(&i, euros)}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-annee" libelle="Année de juin de la période de référence (2025 = juin 2025 à mai 2026)" valeur=annee requis=true inputmode="numeric"/>
            <ChampTexte id="cg-jours" libelle="Jours de congés pris" valeur=jours requis=true inputmode="decimal"/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=calculer>"Calculer l'indemnité"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-prov">
            <h3 id="cg-prov" class="vs-section-titre">"Provision de congés payés"</h3>
            <p class="texte-attenue">"Résultat agrégé par employeur : aucune ligne par personne. Le taux de charges patronales est votre choix, à confirmer par l'expert paie."</p>
            {move || {
                let options: Vec<(String, String)> = match employeurs.get() {
                    Some(Ok(l)) => l.iter().map(|e| (e.id.to_string(), e.raison_sociale.clone())).collect(),
                    _ => Vec::new(),
                };
                view! { <Selection id="cg-e" libelle="Employeur" valeur=employeur options=options requis=true/> }
            }}
            {move || match provisions.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des provisions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| provisions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune provision" message="Aucune provision calculée pour cet employeur."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="rh-carte">
                                {format!("Au {} : {} salarié(s), {} de congés, {} d'indemnités, {} de charges.",
                                    p.au.format("%d/%m/%Y"), p.nb_salaries, phrase_jours(p.jours_milli), euros(p.indemnites_centimes), euros(p.charges_centimes))}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-date" libelle="Provision au (AAAA-MM-JJ)" valeur=date_prov requis=true/>
            <ChampTexte id="cg-taux" libelle="Taux de charges patronales en %" valeur=taux requis=true inputmode="decimal"/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=provisionner>"Calculer la provision"</Bouton>
            </div>
        </section>
    }
}
