//! Sections CPGE (suite) de `/web/postbac` : liste à transmettre à l'université (aperçu puis constat), attestations, résultats de
//! concours, plannings imprimables. Le serveur juge ; l'écran affiche.

use ent_web_api::{
    adresse_attestation_cpge, adresse_liste_universite, adresse_planning_colloscope, Choix,
    ConcoursApi,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{etiquette_colloscope, libelle_resultat_concours};
use super::mon_colloscope::options_resultat;
use super::options;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionsCpgeSuite(
    unite: Uuid,
    annee: Uuid,
    etudiants: Vec<Choix>,
    agents: Vec<Choix>,
) -> impl IntoView {
    view! {
        <ListeUniversite unite=unite annee=annee/>
        <Plannings unite=unite annee=annee agents=agents/>
        <LiensEvaluations unite=unite annee=annee/>
        <Attestations annee=annee etudiants=etudiants.clone()/>
        <Concours annee=annee etudiants=etudiants/>
    }
}

#[component]
fn ListeUniversite(unite: Uuid, annee: Uuid) -> impl IntoView {
    let apercu = LocalResource::new(move || async move {
        session::client().cpge_liste_universite(unite, annee).await
    });
    let faites =
        LocalResource::new(
            move || async move { session::client().cpge_transmissions(unite).await },
        );
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        apercu.refetch();
        faites.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-univ-liste">
            <h2 id="cp-univ-liste" class="vs-section-titre">"Liste à transmettre à l'université"</h2>
            <p>"L'ENT n'envoie rien : téléchargez la liste, transmettez-la, puis constatez la transmission."</p>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let n = l.lignes.len();
                    let sans = l.lignes.iter().filter(|x| x.inscrit_le.is_none()).count();
                    let empreinte = l.empreinte.clone();
                    view! {
                        <p>{format!("{n} étudiant(s) pour {}, dont {sans} sans inscription confirmée.", l.universite_libelle)}</p>
                        {(l.exclus > 0).then(|| view! {
                            <Alerte niveau=Niveau::Info titre="Des élèves à la confidentialité renforcée ne figurent pas dans la liste : à traiter à part."/>
                        })}
                        <p><a class="ui-btn ui-btn--secondaire" href=adresse_liste_universite(unite, annee) download="cpge-universite.csv">"Télécharger (CSV)"</a></p>
                        {(n > 0).then(|| view! {
                            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                let e = empreinte.clone();
                                ecr.lancer(async move {
                                    session::client().cpge_constater_transmission(unite, annee, &e).await?;
                                    Ok("Transmission constatée.".to_string())
                                });
                            })>"Constater la transmission de cette liste"</Bouton>
                        })}
                    }.into_any()
                }
            }}
            {move || match faites.get() {
                Some(Ok(l)) if !l.is_empty() => view! { <ul>{l.into_iter().map(|t| view! {
                    <li>{format!("Transmise le {} à {} : {} étudiant(s)", t.transmise_le, t.universite_libelle, t.nb_etudiants)}</li>
                }).collect_view()}</ul> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Plannings(unite: Uuid, annee: Uuid, agents: Vec<Choix>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().cpge_colloscopes(unite, annee).await
    });
    let colleur = RwSignal::new(String::new());
    let mut opts = vec![(String::new(), "Tous les colleurs".to_string())];
    opts.extend(options(&agents));
    view! {
        <section class="fgc-section" aria-labelledby="cp-plan">
            <h2 id="cp-plan" class="vs-section-titre">"Plannings imprimables"</h2>
            <Selection id="cp-plan-colleur" libelle="Colleur" valeur=colleur options=opts/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun colloscope" message="Rien à imprimer."/> }.into_any(),
                Some(Ok(l)) => {
                    let qui = colleur.get().parse::<Uuid>().ok();
                    view! { <ul>{l.into_iter().map(|c| view! {
                        <li><a href=adresse_planning_colloscope(c.id, qui) download="planning-colles.pdf">{etiquette_colloscope(c.version, &c.origine)}" (PDF)"</a></li>
                    }).collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

/// R-PBA29 : l'évaluation (notée sur 20) qui reçoit la moyenne des notes de colle, par colloscope publié et matière.
#[component]
fn LiensEvaluations(unite: Uuid, annee: Uuid) -> impl IntoView {
    let liens = LocalResource::new(move || async move {
        let colloscopes = session::client().cpge_colloscopes(unite, annee).await?;
        match colloscopes.iter().find(|c| c.etat == "publie") {
            None => Ok(None),
            Some(c) => Ok::<_, ent_web_api::ApiError>(Some((
                c.id,
                session::client().cpge_colle_evaluations(c.id).await?,
            ))),
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liens.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-eval">
            <h2 id="cp-eval" class="vs-section-titre">"Notes de colle et évaluations"</h2>
            <p>"La moyenne des notes de colle d'une matière est reportée dans l'évaluation choisie (notée sur 20)."</p>
            {move || match liens.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liens.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Aucun colloscope publié" message="Publiez un colloscope d'abord."/> }.into_any(),
                Some(Ok(Some((colloscope, matieres)))) => matieres.into_iter().map(|m| {
                    let choix = RwSignal::new(m.evaluation_id.map(|e| e.to_string()).unwrap_or_default());
                    let mut opts = vec![(String::new(), "Aucune".to_string())];
                    opts.extend(m.liables.iter().map(|e| (e.id.to_string(), format!("{} ({})", e.titre, e.date_eval.format("%d/%m/%Y")))));
                    let matiere = m.matiere_id;
                    view! {
                        <div class="ui-barre-filtres">
                            <Selection id=format!("cp-eval-{matiere}") libelle=m.matiere_libelle valeur=choix options=opts/>
                            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                let e = choix.get_untracked().parse::<Uuid>().ok();
                                ecr.lancer(async move {
                                    session::client().cpge_colle_evaluation_lier(colloscope, matiere, e).await?;
                                    Ok("Lien enregistré.".to_string())
                                });
                            })>"Enregistrer"</Bouton>
                        </div>
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Attestations(annee: Uuid, etudiants: Vec<Choix>) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let e = eleve.get();
        async move {
            match e.parse::<Uuid>() {
                Ok(e) => session::client().cpge_attestations(e).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let opts = options(&etudiants);
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-att">
            <h2 id="cp-att" class="vs-section-titre">"Attestation descriptive"</h2>
            <p>"Le contenu est figé à la délivrance ; une nouvelle délivrance crée une version."</p>
            <Selection id="cp-att-eleve" libelle="Étudiant" valeur=eleve options=opts/>
            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                if let Ok(e) = eleve.get_untracked().parse::<Uuid>() {
                    ecr.lancer(async move {
                        session::client().cpge_delivrer_attestation(e, annee).await?;
                        Ok("Attestation délivrée.".to_string())
                    });
                }
            })>"Délivrer pour l'année courante"</Bouton>
            {move || match liste.get() {
                Some(Ok(l)) if !l.is_empty() => view! { <ul>{l.into_iter().map(|a| view! {
                    <li>{format!("{} — version {}, délivrée le {} ", a.annee_libelle, a.version, a.delivree_le)}
                        <a href=adresse_attestation_cpge(a.id) download="attestation-cpge.pdf">"Télécharger"</a></li>
                }).collect_view()}</ul> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Concours(annee: Uuid, etudiants: Vec<Choix>) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().cpge_concours(annee).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let eleve = RwSignal::new(String::new());
    let concours = RwSignal::new(String::new());
    let ecole = RwSignal::new(String::new());
    let resultat = RwSignal::new("admissible".to_string());
    let erreur = RwSignal::new(None::<String>);
    let opts = options(&etudiants);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'étudiant.".to_string()));
            return;
        };
        let c = concours.get_untracked();
        if c.trim().is_empty() {
            erreur.set(Some("Indiquez le concours.".to_string()));
            return;
        }
        erreur.set(None);
        let (s, r) = (ecole.get_untracked(), resultat.get_untracked());
        ecr.lancer(async move {
            session::client()
                .cpge_declarer_concours(Some(e), Some(annee), c.trim(), s.trim(), &r)
                .await?;
            Ok("Résultat enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cp-conc">
            <h2 id="cp-conc" class="vs-section-titre">"Résultats de concours déclarés"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun résultat" message="Les étudiants les déclarent ou vous les saisissez."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|r: ConcoursApi| view! {
                    <li>{r.eleve_libelle}" : "{r.concours}{(!r.ecole.is_empty()).then(|| format!(" ({})", r.ecole))}" — "
                        <strong>{libelle_resultat_concours(&r.resultat)}</strong>
                        {(r.origine == "etudiant").then_some(" (déclaré par l'étudiant)")}</li>
                }).collect_view()}</ul> }.into_any(),
            }}
            <details>
                <summary>"Saisir un résultat"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <Selection id="cp-conc-eleve" libelle="Étudiant" valeur=eleve options=opts requis=true/>
                    <ChampTexte id="cp-conc-nom" libelle="Concours" valeur=concours requis=true/>
                    <ChampTexte id="cp-conc-ecole" libelle="École" valeur=ecole aide="Facultatif."/>
                    <Selection id="cp-conc-res" libelle="Résultat" valeur=resultat options=options_resultat()/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                </form>
            </details>
        </section>
    }
}
