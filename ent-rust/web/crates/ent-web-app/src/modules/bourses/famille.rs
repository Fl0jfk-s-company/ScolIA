//! `/web/mes-bourses` : bourses des enfants du responsable connecté (ou de l'élève majeur). Lecture seule.

use ent_web_api::{ApiError, DossierBourseFamille, EcheanceBourseFamille};
use ent_web_ui::{AccesRefuse, Badge, EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{euros, libelle_mode, ton_echeance, ton_statut, NOMS_TRIMESTRES};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MES_BOURSES: &str = "/web/mes-bourses";

#[component]
pub fn PageBoursesFamille() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().bourses_mes_dossiers().await });
    // Les versements sont un complément : s'ils ne se chargent pas, les dossiers restent lisibles.
    let versements =
        LocalResource::new(|| async { session::client().bourses_mes_echeances().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <Title text="Bourses"/>
        <EnTetePage titre="Bourses" sous_titre="Les demandes de bourse de collège et de lycée de vos enfants".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des bourses…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé aux responsables et aux élèves majeurs."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune demande" message="Aucune demande de bourse n'est enregistrée pour vos enfants. Le secrétariat saisit les dossiers déposés."/>
            }.into_any(),
            Some(Ok(l)) => {
                let versements = versements.get().and_then(|r| r.ok()).unwrap_or_default();
                l.into_iter()
                    .map(|d| {
                        let v: Vec<EcheanceBourseFamille> = versements.iter().filter(|e| e.dossier_id == d.id).cloned().collect();
                        view! { <Dossier dossier=d versements=v/> }
                    })
                    .collect_view()
                    .into_any()
            }
        }}
        <AidesFamille/>
        <FondsFamille/>
    }
}

#[component]
fn Dossier(dossier: DossierBourseFamille, versements: Vec<EcheanceBourseFamille>) -> impl IntoView {
    let titre = format!(
        "{} {} — {}",
        dossier.eleve_prenom, dossier.eleve_nom, dossier.annee_scolaire
    );
    let etiquette = titre.clone();
    let ton = ton_statut(&dossier.statut);
    view! {
        <section class="pile carte" aria-label=etiquette>
            <h2 class="vs-section-titre">{titre}</h2>
            <p>{dossier.campagne_libelle.clone()}" "<Badge libelle=dossier.statut_libelle.clone() ton=ton/></p>
            {dossier.echelon.map(|e| view! { <p>"Échelon : "<strong>{e}</strong></p> })}
            {dossier.montant_annuel_centimes.map(|m| view! { <p>"Montant annuel : "<strong>{euros(m)}</strong></p> })}
            {dossier.mode_versement.as_deref().map(|m| view! { <p>{libelle_mode(m)}</p> })}
            {dossier.trimestres_centimes.map(|t| view! {
                <ul>
                    {t.iter().zip(NOMS_TRIMESTRES).map(|(c, n)| view! { <li>{n}" : "{euros(*c)}</li> }).collect_view()}
                </ul>
            })}
            {(!versements.is_empty()).then(|| view! {
                <h3>"Versements"</h3>
                <ul>
                    {versements.iter().map(|e| {
                        let nom = NOMS_TRIMESTRES.get((e.trimestre.max(1) - 1) as usize).copied().unwrap_or("Trimestre");
                        let quand = e.versee_le.map(|d| format!(" le {}", d.format("%d/%m/%Y")));
                        view! { <li>{nom}" : "{euros(e.montant_centimes)}" "<Badge libelle=e.statut_libelle.clone() ton=ton_echeance(&e.statut)/>{quand}</li> }
                    }).collect_view()}
                </ul>
            })}
            {dossier.motif_libelle.clone().map(|m| view! { <p>"Motif : "{m}</p> })}
        </section>
    }
}

/// Primes et aides locales publiées (lecture seule). Rien à afficher : la section reste absente.
#[component]
fn AidesFamille() -> impl IntoView {
    let aides = LocalResource::new(|| async { session::client().bourses_mes_aides().await });
    view! {
        {move || match aides.get() {
            Some(Ok(a)) if !a.primes.is_empty() || !a.aides_locales.is_empty() => view! {
                <section class="pile carte" aria-labelledby="brs-aides-famille">
                    <h2 id="brs-aides-famille" class="vs-section-titre">"Primes et aides locales"</h2>
                    <ul>
                        {a.primes.into_iter().map(|p| view! {
                            <li>{format!("{} — {} {} : ", p.eleve_prenom, p.nature_libelle, p.annee_scolaire)}<strong>{euros(p.montant_centimes)}</strong></li>
                        }).collect_view()}
                        {a.aides_locales.into_iter().map(|l| view! {
                            <li>{format!("{} — {} ({}, {}) {} : ", l.eleve_prenom, l.dispositif_libelle, l.financeur_libelle, l.cible_libelle, l.annee_scolaire)}<strong>{euros(l.montant_centimes)}</strong></li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

/// Demandes au fonds social et au fonds des cantines (lecture seule) : état, somme et motif codé, jamais l'avis de la commission.
#[component]
fn FondsFamille() -> impl IntoView {
    let demandes =
        LocalResource::new(|| async { session::client().bourses_mes_demandes_fonds().await });
    view! {
        {move || match demandes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="pile carte" aria-labelledby="brs-fonds-famille">
                    <h2 id="brs-fonds-famille" class="vs-section-titre">"Aides du fonds social et des cantines"</h2>
                    <ul>
                        {l.into_iter().map(|d| {
                            let etat = match d.etat.as_str() {
                                "en_cours" => "En cours d'examen",
                                "accordee" => "Accordée",
                                "refusee" => "Refusée",
                                _ => "Annulée",
                            };
                            let somme = match d.montant_accorde_centimes {
                                Some(m) => format!(" : {}", euros(m)),
                                None => String::new(),
                            };
                            let motif = d.motif_libelle.map(|m| format!(" ({m})")).unwrap_or_default();
                            view! {
                                <li>{format!("{} — {}, {} {} · réf. {} · {}{}{}", d.eleve_prenom, d.nature_libelle, d.cible_libelle, d.annee_scolaire, d.reference, etat, somme, motif)}</li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
