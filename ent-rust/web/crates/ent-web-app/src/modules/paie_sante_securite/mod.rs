//! Santé et sécurité au travail (socle 49, lot RH-W6) : `/web/rh/sante-securite`. Visites à demander, accidents à traiter,
//! versions du DUERP, affichages obligatoires. **Aucune donnée médicale** : un avis est un code, un accident n'a ni
//! description ni diagnostic. Le serveur reste l'autorité (droits, jamais sur son propre dossier).

mod formulaires;
pub use formulaires::phrase_amenagement;
pub mod modele;

use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use formulaires::{
    ActionsDuerp, AmenagementsSalarie, Equipements, FormAccident, FormAmenagement, FormDuerp,
    FormVisite, GestesDuerp, GestesVisite,
};
use modele::{
    etat_affichage, libelle_affichage, libelle_avis, libelle_etat_visite, libelle_lieu,
    libelle_motif_visite, phrase_date, reste_a_faire,
};

#[component]
pub fn PageSanteSecurite() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Santé et sécurité au travail"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Santé et sécurité au travail".to_string()
            sous_titre="Visites, accidents, document unique et affichages obligatoires.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_sst() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui tient la santé et la sécurité au travail."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let visites = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_visites(None).await }
    });
    let accidents = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_accidents_a_traiter().await }
    });
    let duerp = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_versions_duerp().await }
    });
    let salaries = LocalResource::new(|| async { session::client().rh_sst_salaries().await });
    let affichages = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_affichages().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="sst-visites">
            <h2 id="sst-visites" class="vs-section-titre">"Visites de santé au travail"</h2>
            {move || match visites.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des visites…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| visites.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune visite" message="Aucune visite n'est à suivre."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|v| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_motif_visite(&v.motif)}</strong>
                                <span>{format!("Salarié {}", v.matricule)}</span>
                                <Badge libelle=libelle_etat_visite(&v.etat) ton=TonEtat::Info/>
                                {v.prevue_le.map(|d| view! { <span>{format!("Prévue le {}", phrase_date(d))}</span> })}
                                {(v.etat == "realisee").then(|| view! { <span class="texte-attenue">{libelle_avis(&v.avis)}</span> })}
                                <GestesVisite id=v.id etat=v.etat.clone() ecriture=ecriture/>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || salaries.get().and_then(Result::ok).map(|l| view! { <FormVisite liste=l ecriture=ecriture/> })}
        </section>
        <section class="rhe-section" aria-labelledby="sst-accidents">
            <h2 id="sst-accidents" class="vs-section-titre">"Accidents du travail à traiter"</h2>
            {move || match accidents.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des accidents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accidents.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucune déclaration ni aucun signalement en attente."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let reste = reste_a_faire(a.benin, a.declaree_le.is_some(), a.signalement_dsn_du_le, a.signalement_dsn_fait_le.is_some());
                            let id = a.id;
                            let peut_declarer = !a.benin && a.declaree_le.is_none();
                            let peut_signaler = a.signalement_dsn_du_le.is_some() && a.signalement_dsn_fait_le.is_none();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{format!("Accident du {}", phrase_date(a.survenu_le))}</strong>
                                    <span>{format!("Salarié {} — {}", a.matricule, libelle_lieu(&a.lieu))}</span>
                                    <span class="texte-attenue">{format!("À faire : {}", reste.join(", "))}</span>
                                    {peut_declarer.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_accident_declare(id, aujourdhui()).await?;
                                                Ok("Déclaration enregistrée.".to_string())
                                            });
                                        })>"Déclaration faite aujourd'hui"</Bouton>
                                    })}
                                    {peut_signaler.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_accident_signale_dsn(id, aujourdhui()).await?;
                                                Ok("Signalement DSN enregistré.".to_string())
                                            });
                                        })>"Signalement DSN fait aujourd'hui"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RegistreBenins version=version/>
            {move || salaries.get().and_then(Result::ok).map(|l| view! { <FormAccident liste=l ecriture=ecriture/> })}
        </section>
        <section class="rhe-section" aria-labelledby="sst-duerp">
            <h2 id="sst-duerp" class="vs-section-titre">"Document unique (DUERP)"</h2>
            {move || match duerp.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du document unique…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| duerp.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune version" message="Aucune version du document unique n'est enregistrée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|v| view! {
                            <li class="rhe-ligne">
                                <strong>{format!("Version {}", v.numero)}</strong>
                                <span>{format!("En vigueur depuis le {}", phrase_date(v.date_effet))}</span>
                                <span class="texte-attenue">{match v.cse_consulte_le {
                                    Some(d) => format!("CSE consulté le {}", phrase_date(d)),
                                    None => "Consultation du CSE non enregistrée".to_string(),
                                }}</span>
                                <span class="texte-attenue">{format!("Conservée jusqu'au {}", phrase_date(v.conserve_jusqu_au))}</span>
                                <GestesDuerp id=v.id consulte=v.cse_consulte_le.is_some() ecriture=ecriture/>
                                <ActionsDuerp version_duerp=v.id version=version ecriture=ecriture/>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <FormDuerp ecriture=ecriture/>
        </section>
        <section class="rhe-section" aria-labelledby="sst-postes">
            <h2 id="sst-postes" class="vs-section-titre">"Aménagements de poste et équipements de protection"</h2>
            {move || match salaries.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des salariés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun salarié" message="Aucun salarié n'est enregistré."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <AmenagementsSalarie liste=l.clone() version=version/>
                    <FormAmenagement liste=l.clone() ecriture=ecriture/>
                    <Equipements liste=l version=version ecriture=ecriture/>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="sst-affichages">
            <h2 id="sst-affichages" class="vs-section-titre">"Affichages obligatoires"</h2>
            {move || match affichages.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des affichages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| affichages.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let (etat, ton) = etat_affichage(a.conforme, a.verifie_le);
                            let code = a.code.clone();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_affichage(&a.code)}</strong>
                                    <Badge libelle=etat ton=ton/>
                                    {a.verifie_le.map(|d| view! { <span class="texte-attenue">{format!("Contrôlé le {}", phrase_date(d))}</span> })}
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let code = code.clone();
                                        ecriture.lancer(async move {
                                            session::client().rh_controler_affichage(&code, aujourdhui(), true, None).await?;
                                            Ok("Contrôle enregistré : conforme.".to_string())
                                        });
                                    })>"Conforme aujourd'hui"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// RHP-207 : le registre des accidents bénins se consulte.
#[component]
fn RegistreBenins(version: RwSignal<u32>) -> impl IntoView {
    let registre = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_accidents_registre().await }
    });
    view! {
        <h3 class="vs-section-titre">"Registre des accidents bénins"</h3>
        {move || match registre.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let benins = l.into_iter().filter(|a| a.benin).collect::<Vec<_>>();
                if benins.is_empty() {
                    view! { <p class="texte-attenue">"Aucun accident bénin enregistré."</p> }.into_any()
                } else {
                    view! {
                        <ul class="rhe-liste">
                            {benins.into_iter().map(|a| view! {
                                <li class="rhe-ligne">{format!("{} : salarié {}, {}", phrase_date(a.survenu_le), a.matricule, libelle_lieu(&a.lieu))}</li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
    }
}
