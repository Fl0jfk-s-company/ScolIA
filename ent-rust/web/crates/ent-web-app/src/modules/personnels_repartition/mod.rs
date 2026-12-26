//! Préparation de la répartition de l'année suivante (socle 6, lot P11d, PRS-50 et PRS-52) :
//! `/web/personnels/repartition`. Réservé à qui détient `services.gerer` ; le serveur reste l'autorité
//! (reconductibilité, titulaires, année courante, confirmation). L'écran propose un aperçu qui n'écrit rien,
//! applique la reconduction, compare N et N+1 puis ouvre la répartition après confirmation.

pub mod modele;

use ent_types::personnels_repartition::ReconductionDto;
use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, EnTetePage, EtatVide, Selection, Squelette, Statistique,
    Variante,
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
    annees_valides, intitule, libelle_decision, libelle_titulaire, phrase_ouverture,
    phrase_reconduction, ton_decision, tuiles_comparaison, tuiles_reconduction, Tuile,
};

#[component]
pub fn PageRepartition() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Répartition de l'année suivante"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Répartition de l'année suivante".to_string()
            sous_titre="Reconduire les services, comparer, puis ouvrir la répartition.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_gerer_services() => {
                view! { <AccesRefuse message="La préparation de la répartition est réservée à la direction et au secrétariat."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Annees/> }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.len() < 2 => view! {
                <EtatVide titre="Une seule année" message="Préparez l'année suivante dans le référentiel avant de répartir les services."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Preparation annees=l/> }.into_any(),
        }}
    }
}

fn options(annees: &[AnneeStatutDto]) -> Vec<(String, String)> {
    annees
        .iter()
        .map(|a| {
            let courante = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{courante}", a.libelle))
        })
        .collect()
}

#[component]
fn Preparation(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let opts = options(&annees);
    // Par défaut : l'année courante comme source, l'année suivante comme cible.
    let source = RwSignal::new(
        annees
            .iter()
            .find(|a| a.courante)
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let cible = RwSignal::new(
        annees
            .iter()
            .find(|a| {
                !a.courante
                    && a.date_debut
                        > annees
                            .iter()
                            .find(|c| c.courante)
                            .map(|c| c.date_fin)
                            .unwrap_or(a.date_debut)
            })
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let avec_titulaires = RwSignal::new(true);
    let apercu = RwSignal::new(None::<ReconductionDto>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let confirmer_reconduction = RwSignal::new(false);
    let confirmer_ouverture = RwSignal::new(false);
    let ids = move || {
        let s = source.get_untracked();
        let c = cible.get_untracked();
        match (Uuid::parse_str(&s), Uuid::parse_str(&c)) {
            (Ok(s), Ok(c)) if annees_valides(&source.get_untracked(), &cible.get_untracked()) => {
                Some((s, c))
            }
            _ => None,
        }
    };
    let valides = Signal::derive(move || annees_valides(&source.get(), &cible.get()));
    let voir_apercu = move |_| {
        if let Some((s, c)) = ids() {
            let avec = avec_titulaires.get_untracked();
            ecriture.lancer(async move {
                let r = session::client()
                    .apercu_reconduction_repartition(s, c, avec)
                    .await?;
                apercu.set(Some(r));
                Ok("Aperçu calculé : rien n'a été écrit.".to_string())
            });
        }
    };
    let reconduire = Callback::new(move |_| {
        if let Some((s, c)) = ids() {
            let avec = avec_titulaires.get_untracked();
            ecriture.lancer(async move {
                let r = session::client().reconduire_repartition(s, c, avec).await?;
                let phrase = phrase_reconduction(&r);
                apercu.set(Some(r));
                Ok(phrase)
            });
        }
    });
    let ouvrir = Callback::new(move |_| {
        if let Some((_, c)) = ids() {
            ecriture.lancer(async move {
                let o = session::client().ouvrir_repartition(c).await?;
                Ok(phrase_ouverture(o.ouverts, o.vacants))
            });
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rpa-section" aria-labelledby="rpa-choix">
            <h2 id="rpa-choix" class="vs-section-titre">"Années"</h2>
            <div class="rpa-formulaire">
                <Selection id="rpa-source" libelle="Année de départ" valeur=source options=opts.clone() requis=true/>
                <Selection id="rpa-cible" libelle="Année à préparer" valeur=cible options=opts requis=true/>
                <Case id="rpa-titulaires" libelle="Reconduire aussi les titulaires" coche=avec_titulaires/>
            </div>
            <div class="rpa-actions">
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !valides.get()) en_cours=ecriture.en_cours on_click=Callback::new(voir_apercu)>
                    "Voir l'aperçu"
                </Bouton>
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || !valides.get()) on_click=Callback::new(move |_| confirmer_reconduction.set(true))>
                    "Reconduire les services"
                </Bouton>
                <Bouton variante=Variante::Danger desactive=Signal::derive(move || !valides.get()) on_click=Callback::new(move |_| confirmer_ouverture.set(true))>
                    "Ouvrir la répartition"
                </Bouton>
            </div>
        </section>
        {move || apercu.get().map(|r| view! { <ResultatReconduction r=r/> })}
        {move || {
            let _ = (version.get(), source.get(), cible.get());
            ids().map(|(s, c)| view! {
                <Comparaison source=s cible=c version=version/>
                <section class="rpa-section" aria-labelledby="rpa-fichiers">
                    <h2 id="rpa-fichiers" class="vs-section-titre">"Télécharger l'année à préparer"</h2>
                    <div class="rpa-actions">
                        <a class="ui-btn ui-btn--secondaire" download="services.csv"
                            href=format!("/web/api/personnels/exports/services?annee_id={c}")>"Un service par ligne"</a>
                        <a class="ui-btn ui-btn--secondaire" download="repartition.csv"
                            href=format!("/web/api/personnels/exports/repartition?annee_id={c}")>"Une personne par ligne"</a>
                    </div>
                </section>
            })
        }}
        <ConfirmationDetaillee
            ouvert=confirmer_reconduction
            id="rpa-reconduire"
            titre="Reconduire les services"
            message=Signal::derive(|| "Créer les services prévus de l'année à préparer à partir de l'année de départ ? L'opération peut être rejouée sans doublon.".to_string())
            libelle_confirmer="Reconduire"
            on_confirmer=reconduire
        />
        <ConfirmationDetaillee
            ouvert=confirmer_ouverture
            id="rpa-ouvrir"
            titre="Ouvrir la répartition"
            message=Signal::derive(|| "Ouvrir la répartition de l'année à préparer ? Les titulaires prévus deviennent visibles des lecteurs habituels des services.".to_string())
            rappel=Signal::derive(|| "Cette confirmation est obligatoire et vaut décision de la direction.".to_string())
            libelle_confirmer="Ouvrir la répartition"
            danger=true
            on_confirmer=ouvrir
        />
    }
}

fn vue_tuiles(tuiles: Vec<Tuile>) -> impl IntoView {
    view! {
        <ul class="rpa-tuiles">
            {tuiles.into_iter().map(|t| view! {
                <li class="rpa-tuile">
                    <Statistique libelle=t.libelle valeur=Signal::derive(move || t.valeur.to_string()) ton=t.ton/>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn ResultatReconduction(r: ReconductionDto) -> impl IntoView {
    let titre = if r.appliquee {
        "Résultat de la reconduction"
    } else {
        "Aperçu de la reconduction"
    };
    let tuiles = tuiles_reconduction(&r);
    view! {
        <section class="rpa-section" aria-labelledby="rpa-resultat">
            <h2 id="rpa-resultat" class="vs-section-titre">{titre}</h2>
            {vue_tuiles(tuiles)}
            {if r.lignes.is_empty() {
                view! { <EtatVide titre="Aucun service" message="L'année de départ ne contient aucun service à reconduire."/> }.into_any()
            } else {
                view! {
                    <ul class="rpa-lignes">
                        {r.lignes.iter().map(|l| view! {
                            <li class="rpa-ligne">
                                <strong>{intitule(l)}</strong>
                                <Badge libelle=libelle_decision(&l.decision) ton=ton_decision(&l.decision)/>
                                <span class="texte-attenue">{libelle_titulaire(&l.titulaire)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Comparaison(source: Uuid, cible: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let c = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .comparaison_repartition(source, cible)
                .await
        }
    });
    view! {
        <section class="rpa-section" aria-labelledby="rpa-comparaison">
            <h2 id="rpa-comparaison" class="vs-section-titre">"Comparaison des deux années"</h2>
            {move || match c.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la comparaison…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| c.refetch())/> }.into_any(),
                Some(Ok(d)) => view! {
                    {vue_tuiles(tuiles_comparaison(&d))}
                    <p class="texte-attenue">{format!("{} agent(s) concerné(s), comparés sans nom.", d.agents.len())}</p>
                }.into_any(),
            }}
        </section>
    }
}
