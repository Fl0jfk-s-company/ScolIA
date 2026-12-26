//! Prévention des atteintes aux élèves (migration 7010) : campagnes annuelles (`/web/prevention`), détail d'une
//! campagne, registre des faits graves à transmettre, et côté familles `/web/ma-prevention` (information et opposition).
//! **Aucune réponse d'élève** n'est saisie ni affichée : le questionnaire se passe sur papier. Routes `/prevention…`.

mod campagne;
mod faits;
pub mod modele;

pub use campagne::PageCampagne;

use ent_types::prevention::{
    CampagneDto, CampagneFamilleDto, NouvelleCampagneBody, ReglagesPreventionDto,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{annee_scolaire, date_fr, date_requise, libelle, options, NATURES};

pub const ADRESSE_PREVENTION: &str = "/web/prevention";
pub const ADRESSE_MA_PREVENTION: &str = "/web/ma-prevention";

/// Personnel : campagnes (celles que la personne conduit ou où elle est désignée).
#[component]
pub fn PagePrevention() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Prévention"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Prévention des violences et du harcèlement".to_string()
            sous_titre="Campagnes annuelles, personnes désignées, oppositions des responsables et faits graves à transmettre. Les réponses des élèves restent sur papier : elles ne sont jamais saisies ici.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Accueil/> }.into_any(),
        }}
    }
}

#[component]
fn Accueil() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = Memo::new(move |_| moteur.get().a("prevention.gerer"));
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().prevention_campagnes().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="pv-campagnes">
            <h2 id="pv-campagnes" class="vs-section-titre">"Campagnes"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Aucune campagne ne vous concerne pour le moment."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <LigneCampagne c=c/> }).collect_view().into_any(),
            }}
        </section>
        {move || gerer.get().then(|| view! {
            <NouvelleCampagne version=version/>
            <faits::FaitsGraves/>
            <Reglages/>
        })}
    }
}

#[component]
fn LigneCampagne(c: CampagneDto) -> impl IntoView {
    let titre = format!(
        "{} {}",
        libelle(&NATURES, &c.nature),
        annee_scolaire(c.annee)
    );
    let adresse = format!("{ADRESSE_PREVENTION}/{}", c.id);
    let etiquette = titre.clone();
    view! {
        <article class="pile" aria-label=etiquette>
            <h3><A href=adresse>{titre.clone()}</A></h3>
            <p>
                {format!("Passation du {} au {}", date_fr(c.passation_debut), date_fr(c.passation_fin))}
                " "
                {if c.close {
                    view! { <Badge libelle="Close".to_string()/> }.into_any()
                } else if c.familles_informees_le.is_none() {
                    view! { <Badge libelle="Familles à informer".to_string() ton=TonEtat::Avertissement/> }.into_any()
                } else {
                    view! { <Badge libelle="En cours".to_string() ton=TonEtat::Info/> }.into_any()
                }}
            </p>
        </article>
    }
}

#[component]
fn NouvelleCampagne(version: RwSignal<u32>) -> impl IntoView {
    let nature = RwSignal::new("vss".to_string());
    let annee = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let creer = move || {
        let Ok(a) = annee.get_untracked().trim().parse::<i16>() else {
            return ecriture.erreur.set(Some(
                "Indiquez l'année de rentrée (2026 pour 2026-2027).".into(),
            ));
        };
        let dates = (
            date_requise(&debut.get_untracked(), "le début de la passation"),
            date_requise(&fin.get_untracked(), "la fin de la passation"),
        );
        let (passation_debut, passation_fin) = match dates {
            (Ok(d), Ok(f)) => (d, f),
            (Err(e), _) | (_, Err(e)) => return ecriture.erreur.set(Some(e)),
        };
        let b = NouvelleCampagneBody {
            nature: nature.get_untracked(),
            annee: a,
            passation_debut,
            passation_fin,
        };
        ecriture.lancer(async move {
            session::client().prevention_creer_campagne(&b).await?;
            Ok("Campagne créée.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="pv-nouvelle">
            <h2 id="pv-nouvelle" class="vs-section-titre">"Nouvelle campagne"</h2>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer(); }>
                <Selection id="pv-nature" libelle="Campagne" valeur=nature options=options(&NATURES)/>
                <ChampTexte id="pv-annee" libelle="Année de rentrée (2026 pour 2026-2027)" valeur=annee inputmode="numeric"/>
                <ChampTexte id="pv-debut" libelle="Début de la passation (JJ/MM/AAAA)" valeur=debut/>
                <ChampTexte id="pv-fin" libelle="Fin de la passation (JJ/MM/AAAA)" valeur=fin/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer la campagne"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Reglages() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lus = LocalResource::new(move || {
        version.get();
        async { session::client().prevention_reglages().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="pv-reglages">
            <h2 id="pv-reglages" class="vs-section-titre">"Réglages"</h2>
            {move || match lus.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lus.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormReglages r=r version=version/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormReglages(r: ReglagesPreventionDto, version: RwSignal<u32>) -> impl IntoView {
    let en_ligne = RwSignal::new(r.opposition_en_ligne);
    let vss = RwSignal::new(r.conservation_vss_ans.to_string());
    let harcelement = RwSignal::new(r.conservation_harcelement_ans.to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let enregistrer = move || {
        let (Ok(a), Ok(b)) = (
            vss.get_untracked().trim().parse::<i16>(),
            harcelement.get_untracked().trim().parse::<i16>(),
        ) else {
            return ecriture
                .erreur
                .set(Some("Indiquez les durées en années.".into()));
        };
        let r = ReglagesPreventionDto {
            opposition_en_ligne: en_ligne.get_untracked(),
            conservation_vss_ans: a,
            conservation_harcelement_ans: b,
        };
        ecriture.lancer(async move {
            session::client().prevention_regler(&r).await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
            <Case id="pv-en-ligne" libelle="Les responsables peuvent écrire leur opposition en ligne" coche=en_ligne/>
            <ChampTexte id="pv-duree-vss" libelle="Conservation des questionnaires révélant une situation (1 à 5 ans)" valeur=vss inputmode="numeric"/>
            <ChampTexte id="pv-duree-h" libelle="Conservation des grilles révélant un harcèlement (1 à 3 ans)" valeur=harcelement inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
        <RetourEcriture ecriture=ecriture/>
    }
}

/// Familles : ce qui est prévu pour chaque enfant, et l'opposition écrite.
#[component]
pub fn PageMaPrevention() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().prevention_famille().await }
    });
    view! {
        <Title text="Prévention"/>
        <EnTetePage titre="Prévention des violences et du harcèlement".to_string()
            sous_titre="Ce qui est proposé à vos enfants cette année, et votre possibilité de vous y opposer.".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien de prévu" message="Aucun questionnaire n'est annoncé pour vos enfants."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|c| view! { <CarteFamille c=c version=version/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn CarteFamille(c: CampagneFamilleDto, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let titre = format!("{} : {}", c.prenom, libelle(&NATURES, &c.nature));
    let (campagne, eleve, opposee) = (c.campagne_id, c.eleve_id, c.opposee);
    let basculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .prevention_famille_opposer(campagne, eleve, !opposee)
                .await?;
            Ok(if opposee {
                "Opposition retirée.".to_string()
            } else {
                "Opposition enregistrée.".to_string()
            })
        });
    });
    view! {
        <article class="pile carte" aria-label=titre.clone()>
            <h2 class="vs-section-titre">{titre.clone()}</h2>
            <p>{format!("Du {} au {}", date_fr(c.passation_debut), date_fr(c.passation_fin))}</p>
            <p>{c.texte.clone()}</p>
            {opposee.then(|| view! { <Badge libelle="Une opposition à la participation est enregistrée".to_string() ton=TonEtat::Avertissement/> })}
            {c.peut_ecrire.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=basculer>
                    {if opposee { "Retirer mon opposition" } else { "M'opposer à la participation de mon enfant" }}
                </Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
        </article>
    }
}
