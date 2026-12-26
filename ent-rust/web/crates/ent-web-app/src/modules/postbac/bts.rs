//! Sections BTS de `/web/postbac` (lot PBA3-a) : référentiel de la spécialité (épreuves, compteur des 120 crédits, publication),
//! classes rattachées, habilitations au CCF, candidats avec leur mode par épreuve, bénéfices de note. Le serveur juge les droits
//! et les règles (garde des 120 crédits, habilitation, verrou du mode) ; l'écran affiche et relaie.

use chrono::NaiveDate;
use ent_web_api::{EpreuveBts, ReferencesPostbac};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::bts_gestes::{
    DecisionModeCandidat, ExigencesStage, RetraitCandidat, RetraitClasse, SessionsCcf,
};
use super::bts_suite::{
    deposer, ChampPiece, CreditsAttestations, Pilotage, PonderationSts, RattachementClasses,
    StagesBts,
};
use crate::modules::cahier::fichiers::FichierChoisi;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Crédits de l'ensemble du diplôme (D643-33).
pub const CREDITS_DIPLOME: i32 = 120;

/// Somme des crédits des épreuves obligatoires.
pub fn total_obligatoire(epreuves: &[EpreuveBts]) -> i32 {
    epreuves
        .iter()
        .filter(|e| !e.facultative)
        .map(|e| i32::from(e.credits))
        .sum()
}

/// Message du compteur de crédits : jamais de publication tant que le total n'est pas de 120.
pub fn message_compteur(total: i32) -> String {
    match total.cmp(&CREDITS_DIPLOME) {
        std::cmp::Ordering::Equal => format!(
            "{total} / {CREDITS_DIPLOME} crédits obligatoires : le référentiel peut être publié."
        ),
        std::cmp::Ordering::Less => format!(
            "{total} / {CREDITS_DIPLOME} crédits obligatoires : il en manque {}.",
            CREDITS_DIPLOME - total
        ),
        std::cmp::Ordering::Greater => format!(
            "{total} / {CREDITS_DIPLOME} crédits obligatoires : {} en trop.",
            total - CREDITS_DIPLOME
        ),
    }
}

pub fn libelle_voie(v: &str) -> &'static str {
    match v {
        "scolaire" => "Scolaire",
        "apprentissage" => "Apprentissage",
        "formation_continue" => "Formation continue",
        _ => "Autre",
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    match m {
        "ccf" => "CCF",
        "ponctuel" => "Ponctuel",
        "benefice" => "Bénéfice de note",
        "dispense" => "Dispense",
        _ => "—",
    }
}

pub fn libelle_etat(e: &str) -> &'static str {
    match e {
        "brouillon" => "Brouillon",
        "publie" => "Publié",
        "remplace" => "Remplacé",
        _ => "—",
    }
}

#[component]
pub fn SectionsBts(unite: Uuid, refs: ReferencesPostbac) -> impl IntoView {
    let annee = refs.annee_courante_id;
    let classes_maj = RwSignal::new(0_u32);
    view! {
        <Pilotage/>
        <Referentiels unite=unite/>
        <Habilitations unite=unite/>
        {move || {
            let _ = classes_maj.get();
            view! { <RattachementClasses unite=unite refs=refs.clone()/> }
        }}
        <Classes unite=unite maj=classes_maj/>
        <SessionsCcf unite=unite annee=annee/>
        <CreditsAttestations unite=unite/>
        <StagesBts unite=unite/>
        <PonderationSts annee=annee/>
        <Benefices/>
    }
}

#[component]
fn Referentiels(unite: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bts_referentiels(unite).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let choisi = RwSignal::new(String::new());
    let specialite = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let arrete = RwSignal::new(String::new());
    let session_1 = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(s) = session_1.get_untracked().trim().parse::<i16>() else {
            erreur.set(Some(
                "Première session : une année (par exemple 2027).".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let (c, l, a) = (
            specialite.get_untracked(),
            libelle.get_untracked(),
            arrete.get_untracked(),
        );
        ecr.lancer(async move {
            session::client()
                .bts_creer_referentiel(unite, c.trim(), l.trim(), a.trim(), s)
                .await?;
            Ok("Référentiel créé en brouillon.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="bts-ref">
            <h2 id="bts-ref" class="vs-section-titre">"Référentiel de la spécialité"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des référentiels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun référentiel" message="Créez le référentiel de la spécialité : épreuves, coefficients et 120 crédits."/> }.into_any(),
                Some(Ok(l)) => {
                    let o: Vec<(String, String)> = l.iter().map(|r| (r.id.to_string(), format!("{} v{} ({})", r.specialite_code, r.version, libelle_etat(&r.etat)))).collect();
                    view! {
                        <Selection id="bts-ref-choix" libelle="Référentiel" valeur=choisi options=o/>
                        {move || choisi.get().parse::<Uuid>().ok().map(|id| view! { <DetailReferentiel id=id recharger=Callback::new(move |_| liste.refetch())/> })}
                    }.into_any()
                }
            }}
            <details>
                <summary>"Créer un référentiel"</summary>
                <form class="fgc-formulaire" on:submit=creer novalidate=true>
                    <ChampTexte id="bts-ref-code" libelle="Code de la spécialité" valeur=specialite requis=true/>
                    <ChampTexte id="bts-ref-lib" libelle="Libellé" valeur=libelle requis=true/>
                    <ChampTexte id="bts-ref-arr" libelle="Arrêté de référence" valeur=arrete requis=true/>
                    <ChampTexte id="bts-ref-ses" libelle="Première session" valeur=session_1 requis=true aide="Année, par exemple 2027."/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Créer"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn DetailReferentiel(id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().bts_referentiel(id).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        recharger.run(());
    }));
    let code = RwSignal::new(String::new());
    let unite_code = RwSignal::new(String::new());
    let lib = RwSignal::new(String::new());
    let coef = RwSignal::new(String::new());
    let credits = RwSignal::new(String::new());
    let facultative = RwSignal::new("non".to_string());
    let forme = RwSignal::new("ponctuel".to_string());
    let nature = RwSignal::new("ecrit".to_string());
    let discipline = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let premiere_suivante = RwSignal::new(String::new());
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(c), Ok(k)) = (
            coef.get_untracked().trim().parse::<i32>(),
            credits.get_untracked().trim().parse::<i16>(),
        ) else {
            erreur.set(Some(
                "Coefficient en centièmes (150 = 1,5) et crédits : des nombres entiers."
                    .to_string(),
            ));
            return;
        };
        erreur.set(None);
        let (co, uc, l, f, fo, n, d) = (
            code.get_untracked(),
            unite_code.get_untracked(),
            lib.get_untracked(),
            facultative.get_untracked() == "oui",
            forme.get_untracked(),
            nature.get_untracked(),
            discipline.get_untracked(),
        );
        ecr.lancer(async move {
            session::client()
                .bts_ajouter_epreuve(
                    id,
                    co.trim(),
                    uc.trim(),
                    l.trim(),
                    c,
                    k,
                    f,
                    &fo,
                    &n,
                    d.trim(),
                )
                .await?;
            Ok("Épreuve ajoutée.".to_string())
        });
    };
    let formes = vec![
        ("ponctuel".to_string(), "Ponctuelle".to_string()),
        (
            "ccf".to_string(),
            "Évaluable en contrôle en cours de formation".to_string(),
        ),
    ];
    let natures = vec![
        ("ecrit".to_string(), "Écrit".to_string()),
        ("oral".to_string(), "Oral".to_string()),
        ("pratique".to_string(), "Pratique".to_string()),
    ];
    let oui_non = vec![
        ("non".to_string(), "Non".to_string()),
        ("oui".to_string(), "Oui (facultative)".to_string()),
    ];
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du référentiel…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => {
                let total = total_obligatoire(&d.epreuves);
                let brouillon = d.referentiel.etat == "brouillon";
                let publie = d.referentiel.etat == "publie";
                let (stages, ep_stages) = (d.stages.clone(), d.epreuves.clone());
                view! {
                    <p>
                        <strong>{d.referentiel.libelle.clone()}</strong>" · "
                        <Badge libelle=libelle_etat(&d.referentiel.etat)/>
                    </p>
                    <Alerte niveau=if total == CREDITS_DIPLOME { Niveau::Info } else { Niveau::Avertissement } titre=message_compteur(total)/>
                    <ul>{d.epreuves.iter().map(|e| {
                        let eid = e.id;
                        view! {
                            <li>
                                {format!("{} — {} · coefficient {},{:02} · {} crédits", e.code, e.libelle, e.coefficient_centiemes / 100, e.coefficient_centiemes % 100, e.credits)}
                                {e.facultative.then_some(" (facultative)")}
                                {brouillon.then(|| view! {
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        ecr.lancer(async move { session::client().bts_supprimer_epreuve(eid).await?; Ok("Épreuve retirée.".to_string()) });
                                    })>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                    <ExigencesStage referentiel=id brouillon=brouillon stages=stages epreuves=ep_stages ecriture=ecr/>
                    {brouillon.then(|| view! {
                        <details>
                            <summary>"Ajouter une épreuve"</summary>
                            <form class="fgc-formulaire" on:submit=ajouter novalidate=true>
                                <ChampTexte id="bts-ep-code" libelle="Code (E1, E2…)" valeur=code requis=true/>
                                <ChampTexte id="bts-ep-uc" libelle="Unité (U1, U2…)" valeur=unite_code requis=true/>
                                <ChampTexte id="bts-ep-lib" libelle="Libellé" valeur=lib requis=true/>
                                <ChampTexte id="bts-ep-disc" libelle="Discipline" valeur=discipline requis=true aide="Code en minuscules, par exemple mathematiques."/>
                                <ChampTexte id="bts-ep-coef" libelle="Coefficient en centièmes" valeur=coef requis=true aide="150 pour 1,5."/>
                                <ChampTexte id="bts-ep-cred" libelle="Crédits" valeur=credits requis=true/>
                                <Selection id="bts-ep-fac" libelle="Facultative" valeur=facultative options=oui_non.clone()/>
                                <Selection id="bts-ep-forme" libelle="Forme d'évaluation" valeur=forme options=formes.clone()/>
                                <Selection id="bts-ep-nat" libelle="Nature" valeur=nature options=natures.clone()/>
                                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                                <div class="fgc-actions">
                                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Ajouter"</Bouton>
                                </div>
                            </form>
                        </details>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours desactive=Signal::derive(move || total != CREDITS_DIPLOME) on_click=Callback::new(move |_| {
                                ecr.lancer(async move {
                                    let p = session::client().bts_publier_referentiel(id).await?;
                                    Ok(if p.avertissement_moins_de_la_moitie_en_ccf {
                                        "Référentiel publié. Attention : moins de la moitié des épreuves obligatoires sont en CCF (D643-19).".to_string()
                                    } else { "Référentiel publié.".to_string() })
                                });
                            })>"Publier le référentiel"</Bouton>
                        </div>
                    })}
                    {publie.then(|| view! {
                        <ChampTexte id="bts-ver-ses" libelle="Première session de la nouvelle version" valeur=premiere_suivante aide="Facultatif : sinon la même que la version actuelle. La version actuelle reste ouverte aux sessions antérieures."/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                let saisie = premiere_suivante.get_untracked();
                                let ses = saisie.trim();
                                let annee = if ses.is_empty() { None } else if let Ok(a) = ses.parse::<i16>() { Some(a) } else {
                                    erreur.set(Some("Première session : une année.".to_string()));
                                    return;
                                };
                                ecr.lancer(async move { session::client().bts_nouvelle_version(id, annee).await?; Ok("Nouvelle version en brouillon.".to_string()) });
                            })>"Préparer une nouvelle version"</Bouton>
                        </div>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    })}
                }.into_any()
            }
        }}
        <RetourEcriture ecriture=ecr/>
    }
}

#[component]
fn Habilitations(unite: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().bts_habilitations(unite).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let specialite = RwSignal::new(String::new());
    let voie = RwSignal::new("scolaire".to_string());
    let fondement = RwSignal::new("plein_droit_contrat".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let a_retirer = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new(String::new());
    let voies = vec![
        ("scolaire".to_string(), "Scolaire".to_string()),
        ("apprentissage".to_string(), "Apprentissage".to_string()),
        (
            "formation_continue".to_string(),
            "Formation continue".to_string(),
        ),
    ];
    let fondements = vec![
        (
            "plein_droit_contrat".to_string(),
            "De plein droit : établissement sous contrat (voie scolaire)".to_string(),
        ),
        (
            "plein_droit_cfa_public".to_string(),
            "De plein droit : CFA public (apprentissage)".to_string(),
        ),
        (
            "arrete_recteur".to_string(),
            "Arrêté du recteur (pièce jointe, 5 ans au plus)".to_string(),
        ),
    ];
    let arrete = RwSignal::new(None::<FichierChoisi>);
    let declarer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = du.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some("Début au format AAAA-MM-JJ.".to_string()));
            return;
        };
        let fin = au.get_untracked();
        let fin = if fin.trim().is_empty() {
            None
        } else if let Ok(f) = fin.trim().parse::<NaiveDate>() {
            Some(f)
        } else {
            erreur.set(Some("Fin au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        let (s, v, f) = (
            specialite.get_untracked(),
            voie.get_untracked(),
            fondement.get_untracked(),
        );
        let piece = arrete.get_untracked();
        if f == "arrete_recteur" && (piece.is_none() || fin.is_none()) {
            erreur.set(Some(
                "L'arrêté du recteur demande la pièce et la date de fin.".to_string(),
            ));
            return;
        }
        ecr.lancer(async move {
            let objet = match &piece {
                Some(p) if f == "arrete_recteur" => Some(deposer(p).await?),
                _ => None,
            };
            session::client()
                .bts_declarer_habilitation(unite, s.trim(), &v, &f, d, fin, objet)
                .await?;
            Ok("Habilitation enregistrée.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="bts-hab">
            <h2 id="bts-hab" class="vs-section-titre">"Habilitations au contrôle en cours de formation"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune habilitation" message="Sans habilitation, toutes les épreuves restent en examen ponctuel."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|h| {
                        let hid = h.id;
                        let retiree = h.retire_le.is_some();
                        view! {
                            <li>
                                {format!("{} · {} · du {}{}", h.specialite_code, libelle_voie(&h.voie), h.du, h.au.map(|a| format!(" au {a}")).unwrap_or_default())}
                                {h.retire_le.map(|r| format!(" · retirée le {r}"))}
                                {(!retiree).then(|| view! {
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        motif.set(String::new());
                                        a_retirer.set(Some(hid));
                                    })>"Retirer"</Bouton>
                                    {move || (a_retirer.get() == Some(hid)).then(|| view! {
                                        <ChampTexte id="bts-hab-motif" libelle="Motif du retrait" valeur=motif requis=true/>
                                        <Bouton variante=Variante::Primaire en_cours=ecr.en_cours desactive=Signal::derive(move || motif.get().trim().is_empty()) on_click=Callback::new(move |_| {
                                            let m = motif.get_untracked();
                                            a_retirer.set(None);
                                            ecr.lancer(async move { session::client().bts_retirer_habilitation(hid, m.trim()).await?; Ok("Habilitation retirée.".to_string()) });
                                        })>"Confirmer le retrait"</Bouton>
                                        " "<Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_retirer.set(None))>"Annuler"</Bouton>
                                    })}
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            <details>
                <summary>"Déclarer une habilitation"</summary>
                <form class="fgc-formulaire" on:submit=declarer novalidate=true>
                    <ChampTexte id="bts-hab-spe" libelle="Code de la spécialité" valeur=specialite requis=true/>
                    <Selection id="bts-hab-voie" libelle="Voie" valeur=voie options=voies.clone()/>
                    <Selection id="bts-hab-fond" libelle="Fondement" valeur=fondement options=fondements.clone()/>
                    <ChampTexte id="bts-hab-du" libelle="Début" valeur=du requis=true aide="AAAA-MM-JJ"/>
                    <ChampTexte id="bts-hab-au" libelle="Fin" valeur=au aide="Facultatif, AAAA-MM-JJ. Obligatoire pour un arrêté du recteur."/>
                    {move || (fondement.get() == "arrete_recteur").then(|| view! { <ChampPiece id="bts-hab-piece" libelle="Arrêté" fichier=arrete/> })}
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn Classes(unite: Uuid, maj: RwSignal<u32>) -> impl IntoView {
    let classes = LocalResource::new(move || {
        let _ = maj.get();
        async move { session::client().bts_classes(unite).await }
    });
    let choisi = RwSignal::new(String::new());
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        choisi.set(String::new());
        maj.update(|v| *v += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="bts-cl">
            <h2 id="bts-cl" class="vs-section-titre">"Classes et candidats"</h2>
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe rattachée" message="Rattachez une classe de BTS à son référentiel pour préparer les candidats."/> }.into_any(),
                Some(Ok(l)) => {
                    let refs_par_classe: Vec<(String, Uuid)> = l.iter().map(|c| (c.id.to_string(), c.referentiel_id)).collect();
                    let o: Vec<(String, String)> = l.iter().map(|c| (c.id.to_string(), format!("{} (année {})", c.classe_libelle, c.annee_formation))).collect();
                    view! {
                        <Selection id="bts-cl-choix" libelle="Classe" valeur=choisi options=o/>
                        {move || {
                            let c = choisi.get();
                            refs_par_classe.iter().find(|(id, _)| *id == c).map(|(cl, r)| {
                                let r = *r;
                                view! {
                                    <Candidats referentiel=r/>
                                    {cl.parse::<Uuid>().ok().map(|cl| view! { <RetraitClasse classe_bts=cl ecriture=ecr/> })}
                                }
                            })
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Candidats(referentiel: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().bts_candidats(referentiel).await },
        );
    let version = RwSignal::new(0_u32);
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des candidats…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun candidat" message="Les candidats de la session se créent depuis la classe."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().filter(|c| c.etat == "actif").map(|c| {
                    let (cid, eid) = (c.id, c.eleve_id);
                    let nom = c.eleve_nom.clone();
                    view! {
                        <li>
                            {format!("{} · session {} · {} · forme {}", c.eleve_nom, c.session, libelle_voie(&c.voie), if c.forme == "progressive" { "progressive" } else { "globale" })}
                            <ApercuModes candidat=cid eleve=eid ecriture=ecr version=version/>
                            <RetraitCandidat candidat=cid nom=nom ecriture=ecr/>
                        </li>
                    }
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn ApercuModes(
    candidat: Uuid,
    eleve: Uuid,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let apercu = LocalResource::new(move || async move {
        let _ = version.get();
        session::client().bts_apercu_modes(candidat).await
    });
    view! {
        {move || match apercu.get() {
            None => view! { <Squelette lignes=1 libelle="Déduction des modes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let a_changer = l.iter().any(|m| m.change && !m.verrouille);
                let epreuves: Vec<(Uuid, String)> = l.iter().filter(|m| !m.verrouille).map(|m| (m.epreuve_id, m.epreuve_code.clone())).collect();
                view! {
                    <ul>{l.into_iter().map(|m| view! {
                        <li>
                            {m.epreuve_code}" : "{libelle_mode(m.actuel.as_deref().unwrap_or(""))}
                            {m.change.then(|| format!(" → proposé : {}", libelle_mode(&m.propose)))}
                            {m.verrouille.then_some(" (verrouillé : une évaluation de CCF est déjà retenue)")}
                        </li>
                    }).collect_view()}</ul>
                    {a_changer.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let n = session::client().bts_appliquer_modes(candidat).await?;
                                Ok(format!("{n} mode(s) appliqué(s)."))
                            });
                        })>"Appliquer les modes proposés"</Bouton>
                    })}
                    {(!epreuves.is_empty()).then(|| view! { <DecisionModeCandidat candidat=candidat eleve=eleve epreuves=epreuves ecriture=ecriture/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Benefices() -> impl IntoView {
    let liste = LocalResource::new(move || async move { session::client().bts_benefices().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let a_renoncer = RwSignal::new(None::<Uuid>);
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="bts-ben">
            <h2 id="bts-ben" class="vs-section-titre">"Bénéfices de note"</h2>
            <p>"Une note supérieure ou égale à 10 se conserve cinq sessions ; la renonciation est définitive."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun bénéfice" message="Un bénéfice se saisit avec le relevé de notes de l'étudiant."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|b| {
                        let bid = b.id;
                        let actif = b.renonce_le.is_none();
                        let nom = b.eleve_nom.clone();
                        view! {
                            <li>
                                {format!("{} — {} {} : {},{:02} (session {}, valable jusqu'à la session {})", b.eleve_nom, b.specialite_code, b.epreuve_code, b.note_centiemes / 100, b.note_centiemes % 100, b.session_obtention, b.valable_jusqu_session)}
                                {(!actif).then_some(" · renoncé")}
                                {actif.then(|| view! {
                                    " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| a_renoncer.set(Some(bid)))>"Renoncer"</Bouton>
                                    {move || (a_renoncer.get() == Some(bid)).then(|| view! {
                                        <p role="alert">{format!("La renonciation de {nom} est définitive : la note ne pourra plus être conservée.")}</p>
                                        <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                            a_renoncer.set(None);
                                            ecr.lancer(async move { session::client().bts_renoncer_benefice(bid).await?; Ok("Renonciation enregistrée.".to_string()) });
                                        })>"Confirmer la renonciation"</Bouton>
                                        " "<Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_renoncer.set(None))>"Annuler"</Bouton>
                                    })}
                                })}
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(credits: i16, facultative: bool) -> EpreuveBts {
        EpreuveBts {
            id: Uuid::nil(),
            code: "E1".into(),
            unite_code: "U1".into(),
            libelle: "x".into(),
            coefficient_centiemes: 100,
            credits,
            facultative,
            forme_voies_ccf: "ponctuel_seul".into(),
            nature: "ecrit".into(),
            discipline: "x".into(),
            annee_formation: None,
        }
    }

    #[test]
    fn le_total_ignore_les_facultatives() {
        assert_eq!(
            total_obligatoire(&[ep(100, false), ep(20, false), ep(5, true)]),
            120
        );
    }

    #[test]
    fn le_compteur_dit_ce_qui_manque() {
        assert!(message_compteur(120).contains("peut être publié"));
        assert!(message_compteur(110).contains("il en manque 10"));
        assert!(message_compteur(125).contains("5 en trop"));
    }

    #[test]
    fn les_libelles_inconnus_ne_plantent_pas() {
        assert_eq!(libelle_mode("?"), "—");
        assert_eq!(libelle_voie("scolaire"), "Scolaire");
    }
}
