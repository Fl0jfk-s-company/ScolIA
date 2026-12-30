//! Examens (socle 38, EX-W1) : tableau des examens de l'année `/web/examens`, session `/web/examens/sessions/:id`,
//! calendrier national `/web/examens/calendrier`, règles et référentiels `/web/examens/reglages`.
//! Routes serveur : `ent-api/src/examens_ex1.rs` et `examens_ex2.rs` (types d'`ent-types::examens`).
//!
//! Le serveur décide de tout (droits `examens.session_gerer` et `examens.parametrer`, états, versions, dates) : l'écran
//! explique ses refus et ne montre un bouton d'écriture que si le moteur de droits le donne. Aucune règle d'examen
//! n'est recalculée ici. Les écrans des autres lots (placement, surveillances, sujets, résultats, oraux…) s'ajoutent
//! au fur et à mesure ; aucun lien vers un écran qui n'existe pas encore.

pub mod calendrier;
pub mod commun;
pub mod conformite;
mod cours_touches;
pub mod gestes;
pub mod gestes_modele;
pub mod inscriptions;
pub mod inscriptions_modele;
pub mod modele;
pub mod organisation;
pub mod organisation_modele;
pub mod perso;
pub mod reglages;
pub mod session;
pub mod sujets_copies;

pub use calendrier::PageCalendrierExamens;
pub use conformite::PageDonneesExamens;
pub use gestes::PageAmenagementsExamens;
pub use inscriptions::{PageInscriptionsExamens, PageMesInscriptions};
pub use organisation::PageEpreuveExamen;
pub use perso::{PageMesConvocationsExamens, PageMesSurveillances};
pub use reglages::PageReglagesExamens;
pub use session::PageSessionExamen;
pub use sujets_copies::PageMesCopies;

use ent_types::examens::SessionExamenDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, GrilleBento, Niveau, Selection, Squelette,
    Statistique, TonEtat, Tuile, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;
use crate::noyau::temps::aujourdhui;
use commun::GardeExamens;
use modele::{
    delai_texte, libelle_etat_session, libelle_nature_date, libelle_nature_session,
    options_nature_session, options_regle_notes, periode, prochaines_echeances, ton_etat_session,
    totaux, trier_sessions, valider_session, BrouillonSession,
};

#[component]
pub fn PageExamens() -> impl IntoView {
    view! {
        <Title text="Examens"/>
        <GardeExamens titre="Examens" sous_titre="Sessions, calendrier national et règles de l'établissement.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let sessions = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_sessions(None).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <nav aria-label="Écrans des examens">
            <ul class="exa-liens">
                <li><a href="/web/examens/amenagements">"Aménagements d'examen"</a></li>
                <li><a href="/web/examens/demandes-amenagement">"Demandes d'aménagement (campagne)"</a></li>
                <li><a href="/web/examens/inscriptions">"Inscriptions aux examens"</a></li>
                <li><a href="/web/examens/donnees">"Données des examens"</a></li>
                <li><a href=navigation::EXAMENS_CALENDRIER>"Calendrier national"</a></li>
                <li><a href=navigation::EXAMENS_REGLAGES>"Règles et référentiels"</a></li>
                <li><a href="/web/examens/tableau-de-bord">"Tableau de bord"</a></li>
                <li><a href="/web/examens/centre">"Centre d'examen"</a></li>
                <li><a href="/web/examens/certifications-passages">"Certifications (Pix, ASSR, PSC1…)"</a></li>
                <li><a href="/web/examens/resultats">"Résultats officiels et diplômes"</a></li>
                <li><a href="/web/examens/ceremonies">"Cérémonies de remise"</a></li>
            </ul>
        </nav>
        {move || match sessions.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des sessions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sessions.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Tableau sessions=l/> }.into_any(),
        }}
        <Echeances/>
        {move || moteur.get().a("examens.session_gerer").then(|| view! { <NouvelleSession ecriture=ecriture/> })}
    }
}

#[component]
fn Tableau(sessions: Vec<SessionExamenDto>) -> impl IntoView {
    let (brouillons, planifiees, annulees, candidats) = totaux(&sessions);
    let jour = aujourdhui();
    let vide = sessions.is_empty();
    let ton_brouillons = if brouillons > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Neutre
    };
    let triees: Vec<SessionExamenDto> = trier_sessions(&sessions, jour)
        .into_iter()
        .cloned()
        .collect();
    view! {
        <GrilleBento libelle="Vue d'ensemble des examens de l'année">
            <Tuile id="exa-t-planifiees" titre="Planifiées">
                <Statistique libelle="Sessions planifiées" valeur=planifiees.to_string() ton=TonEtat::Ok/>
            </Tuile>
            <Tuile id="exa-t-brouillons" titre="À compléter">
                <Statistique libelle="Brouillons" valeur=brouillons.to_string() ton=ton_brouillons/>
            </Tuile>
            <Tuile id="exa-t-candidats" titre="Candidats">
                <Statistique libelle="Candidats (hors sessions annulées)" valeur=candidats.to_string()/>
            </Tuile>
            <Tuile id="exa-t-annulees" titre="Annulées">
                <Statistique libelle="Sessions annulées" valeur=annulees.to_string()/>
            </Tuile>
        </GrilleBento>
        <section aria-labelledby="exa-sessions">
            <h2 id="exa-sessions" class="vs-section-titre">"Sessions de l'année"</h2>
            {if vide {
                view! { <EtatVide titre="Aucune session" message="Aucune session d'examen n'est créée pour cette année."/> }.into_any()
            } else {
                view! {
                    <ul class="jvs-liste">
                        {triees.into_iter().map(|s| view! { <LigneSession s=s/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn LigneSession(s: SessionExamenDto) -> impl IntoView {
    let href = format!("/web/examens/sessions/{}", s.id);
    let resume = format!(
        "{} · {} · {} épreuve(s) · {} candidat(s)",
        libelle_nature_session(&s.nature),
        periode(s.du, s.au),
        s.epreuves,
        s.candidats
    );
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre"><a href=href>{s.titre.clone()}</a></h3>
            <Badge libelle=libelle_etat_session(&s.etat) ton=ton_etat_session(&s.etat)/>
            <p class="texte-attenue">{resume}</p>
        </li>
    }
}

#[component]
fn Echeances() -> impl IntoView {
    let dates =
        LocalResource::new(|| async { session_web::client().examens_calendrier(None).await });
    view! {
        <section aria-labelledby="exa-echeances">
            <h2 id="exa-echeances" class="vs-section-titre">"Prochaines échéances nationales"</h2>
            {move || match dates.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du calendrier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dates.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let jour = aujourdhui();
                    let v = prochaines_echeances(&l, jour, 5);
                    if v.is_empty() {
                        view! {
                            <EtatVide titre="Aucune échéance à venir"
                                message="Le calendrier national n'a pas de date à venir. Les dates se saisissent dans « Calendrier national »."/>
                        }.into_any()
                    } else {
                        view! {
                            <ul class="jvs-liste">
                                {v.into_iter().map(|d| view! {
                                    <li class="jvs-ligne">
                                        <strong>{d.libelle.clone()}</strong>
                                        " "
                                        <span class="texte-attenue">{format!("{} · {} ({})", libelle_nature_date(&d.nature), modele::date_courte(d.le), delai_texte(d.le, jour))}</span>
                                    </li>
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
fn NouvelleSession(ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let nature = RwSignal::new("interne".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let regle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = BrouillonSession {
            titre: titre.get_untracked(),
            nature: nature.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            regle_notes: regle.get_untracked(),
        };
        match valider_session(&b) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_session_creer(&n).await?;
                    titre.set(String::new());
                    Ok("Session créée en brouillon.".to_string())
                });
            }
        }
    };
    let regles: Vec<(String, String)> = std::iter::once((
        String::new(),
        "Règle par défaut (évaluation commune comptée)".to_string(),
    ))
    .chain(options_regle_notes())
    .collect();
    view! {
        <section aria-labelledby="exa-nouvelle">
            <h2 id="exa-nouvelle" class="vs-section-titre">"Créer une session"</h2>
            <p class="texte-attenue">"La session est créée en brouillon : ajoutez ses épreuves et son public, puis planifiez-la."</p>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="exa-s-titre" libelle="Titre" valeur=titre requis=true aide="Par exemple « Brevet blanc de mars »."/>
                <Selection id="exa-s-nature" libelle="Nature" valeur=nature options=options_nature_session() requis=true/>
                <ChampTexte id="exa-s-du" libelle="Premier jour" valeur=du genre="date" requis=true/>
                <ChampTexte id="exa-s-au" libelle="Dernier jour" valeur=au genre="date" requis=true/>
                <Selection id="exa-s-regle" libelle="Prise en compte des notes" valeur=regle options=regles/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer la session"</Bouton>
            </form>
        </section>
    }
}
