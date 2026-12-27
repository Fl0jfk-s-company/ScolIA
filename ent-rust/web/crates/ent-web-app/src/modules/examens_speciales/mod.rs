//! Examens (socle 38, EX9 à EX11) : fraude présumée, oraux et CCF d'une épreuve.
//!
//! `/web/examens/epreuves/:id/suivi` (personnel) : trois sections.
//! - **Fraudes** : constat rattaché à une salle de l'épreuve et à un candidat placé dans cette salle ; rapport (référence et
//!   empreinte du procès-verbal, rédigé hors de l'ENT) ; contresignatures ; déclaration de transmission (une déclaration,
//!   jamais une preuve, R-EX22) ; suite décidée par la direction avec motif. **Aucune sanction n'est proposée ni
//!   automatique** (R-EX24).
//! - **Oraux** : jurys (deux membres au moins), sujets à valider, passages sans chevauchement, proposition de planning
//!   (application explicite), tirage unique de la question, notes en versions, verrou posé par la gestion (R-EX21).
//!   **L'IA ne note jamais** (R-EX27) : aucune suggestion de note.
//! - **CCF** : habilitations, situations avec grille, évaluation par critère ou absence justifiée avec motif, procès-verbal
//!   arrêté (empreinte), signatures, transmission déclarée (le calcul 50/50 du chef-d'œuvre n'est pas encore affiché).
//!
//! Routes serveur : `ent-api/src/examens_ex9.rs`, `examens_ex10.rs`, `examens_ex11.rs`. Le serveur décide de tout ; l'écran
//! ne propose que l'étape suivante et traduit les refus.

pub mod modele;

use ent_types::examens::{CandidatExamenDto, SalleEpreuveDto};
use ent_types::personnels::AgentResumeDto;
use ent_web_api::{CritereDto, FraudeDto, JuryDto, PassageOralDto, SituationDto, SujetOralDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, OptionSegment, Segmente, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::examens::commun::GardeExamens;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;
use crate::noyau::temps::date_heure_paris;
use modele::*;

#[component]
pub fn PageSuiviEpreuve() -> impl IntoView {
    view! {
        <Title text="Fraudes, oraux et CCF"/>
        <GardeExamens titre="Fraudes, oraux et CCF"
            sous_titre="Incidents d'examen, passages oraux et contrôles en cours de formation de l'épreuve.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let section = RwSignal::new("fraudes".to_string());
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Fraudes, oraux et CCF"</span>
        </nav>
        {move || match id.get() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Identifiant d'épreuve invalide."/> }.into_any(),
            Some(id) => view! {
                <Segmente nom="exa-suivi-section" legende="Section" valeur=section
                    options=vec![
                        OptionSegment::new("fraudes", "Fraudes présumées"),
                        OptionSegment::new("oraux", "Oraux"),
                        OptionSegment::new("ccf", "CCF et chef-d'œuvre"),
                    ]/>
                {move || match section.get().as_str() {
                    "oraux" => view! { <Oraux epreuve=id/> }.into_any(),
                    "ccf" => view! { <Ccf epreuve=id/> }.into_any(),
                    _ => view! { <Fraudes epreuve=id/> }.into_any(),
                }}
            }.into_any(),
        }}
    }
}

// ── Références communes : candidats, salles, personnel ────────────────────────────────────────

#[derive(Clone, Default)]
struct Repertoire {
    candidats: Vec<(Uuid, String)>,
    salles: Vec<(Uuid, String)>,
    personnel: Vec<(Uuid, String)>,
}

fn nom_candidat(c: &CandidatExamenDto) -> String {
    format!("{} {}", c.prenom, c.nom)
}

fn personnes(l: Vec<AgentResumeDto>) -> Vec<(Uuid, String)> {
    let mut v: Vec<(Uuid, String)> = l
        .into_iter()
        .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche)))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

fn nom(l: &[(Uuid, String)], id: Uuid) -> String {
    l.iter()
        .find(|(u, _)| *u == id)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| "Non listé".to_string())
}

fn options(l: &[(Uuid, String)], vide: Option<&str>) -> Vec<(String, String)> {
    vide.map(|v| (String::new(), v.to_string()))
        .into_iter()
        .chain(l.iter().map(|(u, n)| (u.to_string(), n.clone())))
        .collect()
}

fn charger_repertoire(epreuve: Uuid) -> LocalResource<Result<Repertoire, ent_web_api::ApiError>> {
    LocalResource::new(move || async move {
        let c = session_web::client();
        let candidats = c.examens_candidats(epreuve).await?;
        let salles: Vec<SalleEpreuveDto> = c.examens_salles(epreuve).await?;
        let personnel = c
            .annuaire_personnel("", "actif")
            .await
            .map(personnes)
            .unwrap_or_default();
        Ok(Repertoire {
            candidats: candidats
                .iter()
                .filter(|c| c.statut == "inscrit")
                .map(|c| (c.id, nom_candidat(c)))
                .collect(),
            salles: salles.into_iter().map(|s| (s.id, s.libelle)).collect(),
            personnel,
        })
    })
}

#[component]
fn AvecRepertoire<F, V>(epreuve: Uuid, contenu: F) -> impl IntoView
where
    F: Fn(Repertoire) -> V + Copy + Send + Sync + 'static,
    V: IntoView + 'static,
{
    let r = charger_repertoire(epreuve);
    view! {
        {move || match r.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des candidats et des salles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(rep)) => contenu(rep).into_any(),
        }}
    }
}

// ── Fraudes ────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Fraudes(epreuve: Uuid) -> impl IntoView {
    view! {
        <AvecRepertoire epreuve=epreuve contenu=move |rep| view! { <FraudesContenu epreuve=epreuve rep=rep/> }/>
    }
}

#[component]
fn FraudesContenu(epreuve: Uuid, rep: Repertoire) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_fraudes(epreuve).await }
    });
    let rep = StoredValue::new(rep);
    view! {
        <section aria-labelledby="exa-fraudes">
            <h2 id="exa-fraudes" class="vs-section-titre">"Fraudes présumées"</h2>
            <p class="texte-attenue">"On constate des faits ; on ne qualifie pas et on ne sanctionne pas ici. La suite est décidée par la direction, avec un motif. Les témoins ne sont visibles que de la gestion."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des dossiers…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun incident" message="Aucune fraude présumée n'a été déclarée pour cette épreuve."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|f| view! { <LigneFraude f=f rep=rep.get_value() ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <DeclarerFraude rep=rep.get_value() ecriture=ecriture/>
        </section>
    }
}

#[component]
fn LigneFraude(f: FraudeDto, rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = f.id;
    let a = actions_fraude(&f);
    let detail = RwSignal::new(false);
    let fiche = LocalResource::new(move || {
        let detail_now = detail.get();
        async move {
            if detail_now {
                Some(session_web::client().examens_fraude(id).await)
            } else {
                None
            }
        }
    });
    let reference = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let observation = RwSignal::new(String::new());
    let decision = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let rapporter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_rapport(&reference.get_untracked(), &texte.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok((r, e)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_fraude_rapporter(id, &r, &e)
                        .await?;
                    Ok("Rapport remis : seule son empreinte est conservée.".to_string())
                });
            }
        }
    };
    let signer = move |refus: bool| match valider_observation(&observation.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(o) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session_web::client()
                    .examens_fraude_signer(id, refus, o.as_deref())
                    .await?;
                Ok(if refus {
                    "Refus de signer mentionné."
                } else {
                    "Procès-verbal contresigné."
                }
                .to_string())
            });
        }
    };
    let decider = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_decision(&decision.get_untracked(), &motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok((d, m)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_fraude_decider(id, &d, &m)
                        .await?;
                    Ok("Dossier clos. Aucune sanction n'est créée par l'ENT.".to_string())
                });
            }
        }
    };
    let candidat = nom(&rep.candidats, f.candidat_id);
    let salle = nom(&rep.salles, f.salle_epreuve_id);
    let personnel = rep.personnel.clone();
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{candidat.clone()}</h3>
            <Badge libelle=libelle_etat_fraude(&f.etat) ton=ton_etat_fraude(&f.etat)/>
            {f.note_suspendue.then(|| view! { <Badge libelle="Note suspendue" ton=TonEtat::Avertissement/> })}
            <p class="texte-attenue">{format!("Salle : {salle} · déclaré le {}", date_heure_paris(f.declare_le))}</p>
            {f.transmission_declaree_le.map(|t| view! { <p class="texte-attenue">{format!("Transmission déclarée le {} (déclaration, pas une preuve de réception).", date_heure_paris(t))}</p> })}
            {f.decision.clone().map(|d| view! { <p>{format!("Suite : {}", libelle_decision(&d))}</p> })}
            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Afficher le dossier de {candidat}")
                on_click=Callback::new(move |_| detail.update(|d| *d = !*d))>"Dossier"</Bouton>
            {move || detail.get().then(|| match fiche.get().flatten() {
                None => view! { <Squelette lignes=2 libelle="Chargement du dossier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
                Some(Ok(d)) => {
                    let temoins = d.temoins.iter().map(|t| nom(&personnel, *t)).collect::<Vec<_>>().join(", ");
                    view! {
                        <div class="exa-detail">
                            <p>{d.constat}</p>
                            {d.pieces_saisies.map(|p| view! { <p class="texte-attenue">{format!("Pièces saisies : {p}")}</p> })}
                            {(!temoins.is_empty()).then(|| view! { <p class="texte-attenue">{format!("Témoins : {temoins}")}</p> })}
                            {d.rapport_ref.map(|r| view! { <p class="texte-attenue">{format!("Rapport : {r}")}</p> })}
                            {d.decision_motif.map(|m| view! { <p class="texte-attenue">{format!("Motif de la décision : {m}")}</p> })}
                            {(!d.signatures.is_empty()).then(|| view! {
                                <ul>{d.signatures.iter().map(|s| view! {
                                    <li>{format!("{} : {}{}", nom(&personnel, s.user_id), if s.refus { "refus de signer" } else { "contresigné" },
                                        s.observation.as_ref().map(|o| format!(" (« {o} »)")).unwrap_or_default())}</li>
                                }).collect_view()}</ul>
                            })}
                        </div>
                    }.into_any()
                }
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {a.rapport.then(|| view! {
                <form class="exa-formulaire" on:submit=rapporter novalidate=true>
                    <ChampTexte id=format!("exa-fr-ref-{id}") libelle="Référence du procès-verbal" valeur=reference requis=true/>
                    <ZoneTexte id=format!("exa-fr-txt-{id}") libelle="Texte du rapport" valeur=texte requis=true
                        aide="Le texte n'est pas envoyé : l'ENT n'en garde que la référence et l'empreinte SHA-256."/>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Remettre le rapport"</Bouton>
                </form>
            })}
            {a.signature.then(|| view! {
                <div class="exa-formulaire">
                    <ChampTexte id=format!("exa-fr-obs-{id}") libelle="Observation (facultative)" valeur=observation/>
                    <div class="exa-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| signer(false))>"Contresigner"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| signer(true))>"Refuser de signer (mentionné)"</Bouton>
                    </div>
                </div>
            })}
            {move || (moteur.get().a("examens.parametrer") && a.transmission).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_fraude_transmission(id).await?;
                        Ok("Transmission déclarée au chef de centre.".to_string())
                    }))>"Déclarer la transmission au chef de centre"</Bouton>
            })}
            {move || (moteur.get().a("examens.parametrer") && a.decision).then(|| view! {
                <form class="exa-formulaire" on:submit=decider novalidate=true>
                    <Selection id=format!("exa-fr-dec-{id}") libelle="Suite donnée (direction)" valeur=decision requis=true
                        options=options_suite()/>
                    <ZoneTexte id=format!("exa-fr-mot-{id}") libelle="Motif" valeur=motif requis=true/>
                    <Bouton variante=Variante::Danger soumettre=true en_cours=ecriture.en_cours>"Clore le dossier"</Bouton>
                </form>
            })}
        </li>
    }
}

fn options_suite() -> Vec<(String, String)> {
    std::iter::once((String::new(), "—".to_string()))
        .chain(options_decision())
        .collect()
}

#[component]
fn DeclarerFraude(rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let salle = RwSignal::new(String::new());
    let candidat = RwSignal::new(String::new());
    let constat = RwSignal::new(String::new());
    let pieces = RwSignal::new(String::new());
    let temoin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let (o_salles, o_cand, o_pers) = (
        options(&rep.salles, Some("—")),
        options(&rep.candidats, Some("—")),
        options(&rep.personnel, Some("Aucun")),
    );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_declaration(
            &salle.get_untracked(),
            &candidat.get_untracked(),
            &constat.get_untracked(),
            &pieces.get_untracked(),
            &temoin.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client().examens_fraude_declarer(&n).await?;
                    Ok("Faits constatés enregistrés ; la note du candidat est suspendue jusqu'à la décision.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Déclarer des faits"</h3>
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="exa-df-salle" libelle="Salle" valeur=salle options=o_salles requis=true/>
            <Selection id="exa-df-cand" libelle="Candidat placé dans cette salle" valeur=candidat options=o_cand requis=true/>
            <ZoneTexte id="exa-df-constat" libelle="Faits constatés" valeur=constat requis=true
                aide="Décrivez ce qui a été vu, sans le qualifier."/>
            <ChampTexte id="exa-df-pieces" libelle="Pièces saisies (facultatif)" valeur=pieces/>
            <Selection id="exa-df-temoin" libelle="Témoin (facultatif)" valeur=temoin options=o_pers/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le constat"</Bouton>
        </form>
    }
}

// ── Oraux ──────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Oraux(epreuve: Uuid) -> impl IntoView {
    view! {
        <AvecRepertoire epreuve=epreuve contenu=move |rep| view! { <OrauxContenu epreuve=epreuve rep=rep/> }/>
    }
}

#[component]
fn OrauxContenu(epreuve: Uuid, rep: Repertoire) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let juries = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_oral_juries(epreuve).await }
    });
    let sujets = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_oral_sujets(epreuve).await }
    });
    let passages = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_oral_passages(epreuve).await }
    });
    let rep = StoredValue::new(rep);
    view! {
        <section aria-labelledby="exa-oraux">
            <h2 id="exa-oraux" class="vs-section-titre">"Oraux"</h2>
            <p class="texte-attenue">"Le jury note ; l'ENT ne suggère aucune note. Les familles voient le créneau, le jury et la salle, jamais la note ni la question tirée. Après le verrou, seule la gestion corrige, par une nouvelle version motivée."</p>
            <RetourEcriture ecriture=ecriture/>

            <h3 class="vs-section-titre">"Jurys"</h3>
            {move || match juries.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des jurys…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| juries.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun jury" message="Créez un jury de deux membres au moins."/> }.into_any(),
                Some(Ok(l)) => {
                    let pers = rep.with_value(|r| r.personnel.clone());
                    view! { <ul class="jvs-liste">{l.into_iter().map(|j: JuryDto| view! {
                        <li class="jvs-ligne"><strong>{j.libelle}</strong>
                            <span class="texte-attenue">{format!(" · {}", j.membres.iter().map(|m| nom(&pers, *m)).collect::<Vec<_>>().join(", "))}</span></li>
                    }).collect_view()}</ul> }.into_any()
                }
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! { <NouveauJury epreuve=epreuve rep=rep.get_value() ecriture=ecriture/> })}

            <h3 class="vs-section-titre">"Sujets et projets déclarés"</h3>
            {move || match sujets.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des sujets…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sujets.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun sujet déclaré"/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="jvs-liste">{l.into_iter().map(|s| view! { <LigneSujet s=s rep=rep.get_value() ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
            }}

            {move || moteur.get().a("examens.session_gerer").then(|| view! { <DeposerQuestion rep=rep.get_value() ecriture=ecriture/> })}

            <h3 class="vs-section-titre">"Passages"</h3>
            {move || match passages.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des passages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| passages.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun passage" message="Planifiez les passages ci-dessous."/> }.into_any(),
                Some(Ok(l)) => {
                    let juries_l = juries.get().and_then(Result::ok).unwrap_or_default();
                    view! { <ul class="jvs-liste">{l.into_iter().map(|p| view! {
                        <LignePassage p=p rep=rep.get_value() juries=juries_l.clone() ecriture=ecriture/>
                    }).collect_view()}</ul> }.into_any()
                }
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| {
                let juries_l = juries.get().and_then(Result::ok).unwrap_or_default();
                view! {
                    <PlanifierPassage epreuve=epreuve rep=rep.get_value() juries=juries_l ecriture=ecriture/>
                    <Verrou epreuve=epreuve ecriture=ecriture/>
                }
            })}
        </section>
    }
}

#[component]
fn NouveauJury(epreuve: Uuid, rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let m1 = RwSignal::new(String::new());
    let m2 = RwSignal::new(String::new());
    let m3 = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let o = options(&rep.personnel, Some("—"));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let membres: Vec<Uuid> = [m1, m2, m3]
            .iter()
            .filter_map(|m| m.get_untracked().parse::<Uuid>().ok())
            .collect();
        match valider_jury(&libelle.get_untracked(), &membres) {
            Err(m) => erreur.set(Some(m)),
            Ok((l, m)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_oral_jury_creer(epreuve, &l, &m)
                        .await?;
                    Ok("Jury créé.".to_string())
                });
            }
        }
    };
    view! {
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id="exa-jury-lib" libelle="Nouveau jury" valeur=libelle requis=true/>
            <Selection id="exa-jury-m1" libelle="Membre 1" valeur=m1 options=o.clone() requis=true/>
            <Selection id="exa-jury-m2" libelle="Membre 2" valeur=m2 options=o.clone() requis=true/>
            <Selection id="exa-jury-m3" libelle="Membre 3 (facultatif)" valeur=m3 options=o/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le jury"</Bouton>
        </form>
    }
}

#[component]
fn LigneSujet(s: SujetOralDto, rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.id;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let a_examiner = s.etat == "declare";
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{s.intitule.clone()}</h3>
            <Badge libelle=libelle_etat_sujet(&s.etat) ton=if a_examiner { TonEtat::Avertissement } else { TonEtat::Neutre }/>
            <p class="texte-attenue">{format!("Candidat : {}", nom(&rep.candidats, s.candidat_id))}</p>
            {s.motif.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif : {m}")}</p> })}
            {move || (moteur.get().a("examens.session_gerer") && a_examiner).then(|| view! {
                <div class="exa-formulaire">
                    <ChampTexte id=format!("exa-suj-mot-{id}") libelle="Motif du refus" valeur=motif/>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <div class="exa-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session_web::client().examens_oral_sujet_decider(id, true, None).await?;
                                Ok("Sujet validé.".to_string())
                            }))>"Valider"</Bouton>
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                let m = motif.get_untracked();
                                if m.trim().is_empty() { erreur.set(Some("Un refus se motive.".into())); return; }
                                erreur.set(None);
                                ecriture.lancer(async move {
                                    session_web::client().examens_oral_sujet_decider(id, false, Some(m.trim())).await?;
                                    Ok("Sujet refusé.".to_string())
                                });
                            })>"Refuser"</Bouton>
                    </div>
                </div>
            })}
        </li>
    }
}

#[component]
fn LignePassage(
    p: PassageOralDto,
    rep: Repertoire,
    juries: Vec<JuryDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = p.id;
    let moteur = use_droits_moteur();
    let verrouille = p.verrouille;
    let planifie = p.etat == "planifie";
    let ouvert = RwSignal::new(false);
    let note = RwSignal::new(String::new());
    let appreciation = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let notes = LocalResource::new(move || {
        let _ = version.get();
        let ouvert_now = ouvert.get();
        async move {
            if ouvert_now {
                Some(session_web::client().examens_oral_notes(id).await)
            } else {
                None
            }
        }
    });
    let ecrit = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_note(
            &note.get_untracked(),
            &appreciation.get_untracked(),
            &motif.get_untracked(),
            verrouille,
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecrit.lancer(async move {
                    let v = session_web::client().examens_oral_noter(id, &n).await?;
                    Ok(format!("Note enregistrée (version {v})."))
                });
            }
        }
    };
    let jury = juries
        .iter()
        .find(|j| j.id == p.jury_id)
        .map(|j| j.libelle.clone())
        .unwrap_or_else(|| "Jury".into());
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{nom(&rep.candidats, p.candidat_id)}</h3>
            <Badge libelle=libelle_etat_passage(&p.etat) ton=ton_etat_passage(&p.etat)/>
            {verrouille.then(|| view! { <Badge libelle="Verrouillé" ton=TonEtat::Info/> })}
            {p.rattrape_de.map(|_| view! { <Badge libelle="Rattrapage" ton=TonEtat::Neutre/> })}
            <p class="texte-attenue">{format!("{} · {} → {}", jury, date_heure_paris(p.debut), date_heure_paris(p.fin))}</p>
            {p.question_tiree.clone().map(|q| view! { <p>{format!("Question tirée : {q}")}</p> })}
            <div class="exa-actions">
                {planifie.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session_web::client().examens_oral_marquer(id, false).await?;
                            Ok("Passage marqué tenu : les notes peuvent être saisies.".to_string())
                        }))>"Passage tenu"</Bouton>
                })}
                {planifie.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let q = session_web::client().examens_oral_tirer(id).await?;
                        Ok(format!("Question tirée : {q}"))
                    }))>"Tirer la question"</Bouton>
                })}
                {planifie.then(|| view! {
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_oral_marquer(id, true).await?;
                        Ok("Absence notée (définitive : seul un rattrapage replace le passage) ; le passage reste en trace.".to_string())
                    }))>"Absent (définitif)"</Bouton>
                })}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Notes"</Bouton>
            </div>
            {(p.etat == "absent").then(|| {
                let (candidat, rep, juries) = (p.candidat_id, rep.clone(), juries.clone());
                view! {
                    {move || moteur.get().a("examens.session_gerer").then(|| view! {
                        <Rattrapage passage=id candidat=candidat rep=rep.clone() juries=juries.clone() ecriture=ecriture/>
                    })}
                }
            })}
            {move || ouvert.get().then(|| view! {
                <div class="exa-detail">
                    <RetourEcriture ecriture=ecrit/>
                    {match notes.get().flatten() {
                        None => view! { <Squelette lignes=1 libelle="Chargement des notes…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| notes.refetch())/> }.into_any(),
                        Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune note saisie."</p> }.into_any(),
                        Some(Ok(l)) => view! { <ul>{l.into_iter().map(|n| view! {
                            <li>{format!("Version {} : {} / 20{}{}", n.version, formater_note(n.note),
                                n.appreciation.map(|a| format!(" — {a}")).unwrap_or_default(),
                                n.motif_correction.map(|m| format!(" (correction : {m})")).unwrap_or_default())}</li>
                        }).collect_view()}</ul> }.into_any(),
                    }}
                    <form class="exa-formulaire" on:submit=noter novalidate=true>
                        <ChampTexte id=format!("exa-note-{id}") libelle="Note sur 20" valeur=note requis=true inputmode="decimal"/>
                        <ChampTexte id=format!("exa-app-{id}") libelle="Appréciation (facultative)" valeur=appreciation/>
                        {verrouille.then(|| view! { <ChampTexte id=format!("exa-corr-{id}") libelle="Motif de la correction (passage verrouillé)" valeur=motif requis=true/> })}
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecrit.en_cours>"Enregistrer une nouvelle version"</Bouton>
                    </form>
                </div>
            })}
        </li>
    }
}

/// Grand oral : la question préparée par le candidat, qui sera tirée le jour du passage.
#[component]
fn DeposerQuestion(rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let candidat = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let o_cand = options(&rep.candidats, Some("—"));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(c) = Uuid::parse_str(&candidat.get_untracked()) else {
            return erreur.set(Some("Choisissez le candidat.".into()));
        };
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            return erreur.set(Some("Écrivez la question.".into()));
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session_web::client()
                .examens_oral_question_deposer(c, &t)
                .await?;
            texte.set(String::new());
            Ok("Question déposée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Déposer une question de grand oral"</summary>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="exa-q-cand" libelle="Candidat" valeur=candidat options=o_cand requis=true/>
                <ZoneTexte id="exa-q-texte" libelle="Question" valeur=texte requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Déposer"</Bouton>
            </form>
        </details>
    }
}

/// Un passage marqué absent se rattrape par un nouveau passage ; l'absence reste en trace.
#[component]
fn Rattrapage(
    passage: Uuid,
    candidat: Uuid,
    rep: Repertoire,
    juries: Vec<JuryDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let jury = RwSignal::new(String::new());
    let salle = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let o_jury: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(juries.iter().map(|j| (j.id.to_string(), j.libelle.clone())))
        .collect();
    let o_salle = options(&rep.salles, Some("Aucune"));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_passage_oral(
            &candidat.to_string(),
            &jury.get_untracked(),
            &salle.get_untracked(),
            &jour.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_oral_rattrapage(
                            passage,
                            n.jury_id,
                            n.salle_epreuve_id,
                            n.debut,
                            n.fin,
                        )
                        .await?;
                    Ok("Rattrapage planifié.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Planifier un rattrapage"</summary>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("exa-rat-j-{passage}") libelle="Jury" valeur=jury options=o_jury requis=true/>
                <Selection id=format!("exa-rat-s-{passage}") libelle="Salle" valeur=salle options=o_salle/>
                <ChampTexte id=format!("exa-rat-d-{passage}") libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id=format!("exa-rat-h-{passage}") libelle="Début (heure de Paris)" valeur=debut genre="time" requis=true/>
                <ChampTexte id=format!("exa-rat-f-{passage}") libelle="Fin" valeur=fin genre="time" requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Planifier le rattrapage"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn PlanifierPassage(
    epreuve: Uuid,
    rep: Repertoire,
    juries: Vec<JuryDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let candidat = RwSignal::new(String::new());
    let jury = RwSignal::new(String::new());
    let salle = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let duree = RwSignal::new("20".to_string());
    let pause = RwSignal::new(String::new());
    let proposition = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let o_jury: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(juries.iter().map(|j| (j.id.to_string(), j.libelle.clone())))
        .collect();
    let (o_cand, o_salle) = (
        options(&rep.candidats, Some("—")),
        options(&rep.salles, Some("Aucune")),
    );
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_passage_oral(
            &candidat.get_untracked(),
            &jury.get_untracked(),
            &salle.get_untracked(),
            &jour.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_oral_passage_planifier(epreuve, &n)
                        .await?;
                    Ok("Passage planifié.".to_string())
                });
            }
        }
    };
    let planning = move |appliquer: bool| match valider_planning(
        &jury.get_untracked(),
        &salle.get_untracked(),
        &jour.get_untracked(),
        &debut.get_untracked(),
        &duree.get_untracked(),
        &pause.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(d) => {
            erreur.set(None);
            if appliquer {
                ecriture.lancer(async move {
                    let p = session_web::client()
                        .examens_oral_planning(epreuve, &d, true)
                        .await?;
                    Ok(format!("{} passages planifiés.", p.passages.len()))
                });
            } else {
                leptos::task::spawn_local(async move {
                    match session_web::client().examens_oral_planning(epreuve, &d, false).await {
                            Ok(p) => proposition.set(Some(format!("{} passages proposés (ordre alphabétique) ; rien n'est écrit tant que vous n'appliquez pas.", p.passages.len()))),
                            Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                        }
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Planifier"</h3>
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="exa-pl-jury" libelle="Jury" valeur=jury options=o_jury requis=true/>
            <Selection id="exa-pl-salle" libelle="Salle" valeur=salle options=o_salle/>
            <ChampTexte id="exa-pl-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id="exa-pl-debut" libelle="Début (heure de Paris)" valeur=debut genre="time" requis=true/>
            <Selection id="exa-pl-cand" libelle="Candidat (un passage seul)" valeur=candidat options=o_cand/>
            <ChampTexte id="exa-pl-fin" libelle="Fin (un passage seul)" valeur=fin genre="time"/>
            <ChampTexte id="exa-pl-duree" libelle="Durée d'un passage, en minutes (planning)" valeur=duree genre="number"/>
            <ChampTexte id="exa-pl-pause" libelle="Pause entre deux passages, en minutes" valeur=pause genre="number"/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || proposition.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
            <div class="exa-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Planifier ce passage"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| planning(false))>"Proposer un planning"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| planning(true))>"Appliquer le planning"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Verrou(epreuve: Uuid, ecriture: Ecriture) -> impl IntoView {
    view! {
        <h3 class="vs-section-titre">"Verrou de notation"</h3>
        <p class="texte-attenue">"Quand le jury a terminé, verrouillez : ensuite seule la gestion corrige, par une nouvelle version motivée."</p>
        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
            on_click=Callback::new(move |_| ecriture.lancer(async move {
                let n = session_web::client().examens_oral_verrouiller(epreuve).await?;
                Ok(format!("{n} passages verrouillés."))
            }))>"Verrouiller les notes de l'épreuve"</Bouton>
    }
}

// ── CCF et chef-d'œuvre ────────────────────────────────────────────────────────────────────────

#[component]
fn Ccf(epreuve: Uuid) -> impl IntoView {
    view! {
        <AvecRepertoire epreuve=epreuve contenu=move |rep| view! { <CcfContenu epreuve=epreuve rep=rep/> }/>
    }
}

#[component]
fn CcfContenu(epreuve: Uuid, rep: Repertoire) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let situations = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_ccf_situations(epreuve).await }
    });
    let rep = StoredValue::new(rep);
    view! {
        <section aria-labelledby="exa-ccf">
            <h2 id="exa-ccf" class="vs-section-titre">"CCF et chef-d'œuvre"</h2>
            <p class="texte-attenue">"Une situation n'accepte que des évaluateurs habilités à sa date. Le procès-verbal ne s'arrête que si tous les candidats sont évalués ; la transmission est une déclaration, pas une preuve."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match situations.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des situations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| situations.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune situation" message="Créez une situation avec sa grille."/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="jvs-liste">{l.into_iter().map(|s| view! { <LigneSituation s=s rep=rep.get_value() ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
            }}
            {move || moteur.get().a("examens.session_gerer").then(|| view! { <NouvelleSituation epreuve=epreuve rep=rep.get_value() ecriture=ecriture/> })}
            {move || moteur.get().a("examens.parametrer").then(|| view! { <Habilitations rep=rep.get_value()/> })}
        </section>
    }
}

#[component]
fn LigneSituation(s: SituationDto, rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.id;
    let prevue = s.etat == "prevue";
    let criteres: Vec<CritereDto> = s.criteres.clone();
    let candidat = RwSignal::new(String::new());
    let statut = RwSignal::new("evalue".to_string());
    let motif = RwSignal::new(String::new());
    let saisies: Vec<RwSignal<String>> = criteres
        .iter()
        .map(|_| RwSignal::new(String::new()))
        .collect();
    let erreur = RwSignal::new(None::<String>);
    let o_cand = options(&rep.candidats, Some("—"));
    let evaluer = {
        let criteres = criteres.clone();
        let saisies = saisies.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let Ok(c) = candidat.get_untracked().parse::<Uuid>() else {
                erreur.set(Some("Choisissez le candidat.".into()));
                return;
            };
            let st = statut.get_untracked();
            let (points, mot) = if st == "evalue" {
                let vals: Vec<String> = saisies.iter().map(|s| s.get_untracked()).collect();
                match valider_points(&criteres, &vals) {
                    Ok(p) => (p, None),
                    Err(m) => {
                        erreur.set(Some(m));
                        return;
                    }
                }
            } else {
                match valider_motif_decision(&motif.get_untracked()) {
                    Ok(m) => (vec![], m),
                    Err(m) => {
                        erreur.set(Some(m));
                        return;
                    }
                }
            };
            erreur.set(None);
            ecriture.lancer(async move {
                let n = session_web::client()
                    .examens_ccf_evaluer(id, c, &st, &points, mot.as_deref())
                    .await?;
                Ok(match n {
                    Some(n) => format!("Évaluation enregistrée : {} / 20.", formater_note(n)),
                    None => "Décision enregistrée.".to_string(),
                })
            });
        }
    };
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{s.libelle.clone()}</h3>
            <Badge libelle=libelle_etat_situation(&s) ton=ton_etat_situation(&s)/>
            <p class="texte-attenue">{format!("{} · {} · {}", libelle_genre(&s.genre), s.discipline, date_heure_paris(s.prevue_le))}</p>
            {s.remplace_id.map(|_| view! { <Badge libelle="Situation de remplacement" ton=TonEtat::Info/> })}
            <p>{format!("{} candidat(s) restent à évaluer · {} évaluateur(s) · {} signature(s)", s.candidats_manquants, s.evaluateurs.len(), s.signatures.len())}</p>
            {prevue.then(|| view! {
                <form class="exa-formulaire" on:submit=evaluer.clone() novalidate=true>
                    <Selection id=format!("exa-ev-c-{id}") libelle="Candidat à évaluer" valeur=candidat options=o_cand.clone() requis=true/>
                    <Selection id=format!("exa-ev-s-{id}") libelle="Résultat" valeur=statut
                        options=vec![("evalue".to_string(), "Évalué".to_string()), ("absent_justifie".to_string(), "Absence justifiée".to_string()), ("dispense".to_string(), "Dispense".to_string())]/>
                    {move || (statut.get() == "evalue").then(|| view! {
                        {criteres.iter().zip(saisies.iter()).map(|(c, v)| view! {
                            <ChampTexte id=format!("exa-pt-{}-{}", id, c.id) libelle=format!("{} (sur {})", c.libelle, formater_note(c.maximum)) valeur=*v requis=true inputmode="decimal"/>
                        }).collect_view()}
                    })}
                    {move || (statut.get() != "evalue").then(|| view! {
                        <ChampTexte id=format!("exa-ev-m-{id}") libelle="Motif (décision seulement, aucune pièce médicale)" valeur=motif requis=true/>
                    })}
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </form>
            })}
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <div class="exa-actions">
                    {prevue.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let e = session_web::client().examens_ccf_pv_arreter(id).await?;
                                Ok(format!("Procès-verbal arrêté (empreinte {}…).", &e[..12.min(e.len())]))
                            }))>"Arrêter le procès-verbal"</Bouton>
                    })}
                    {(!prevue && s.transmission_declaree_le.is_none()).then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session_web::client().examens_ccf_transmission(id).await?;
                                Ok("Transmission déclarée (déclaration, pas une preuve de réception).".to_string())
                            }))>"Déclarer la transmission"</Bouton>
                    })}
                </div>
            })}
            {(!prevue).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_ccf_pv_signer(id).await?;
                        Ok("Procès-verbal signé.".to_string())
                    }))>"Signer le procès-verbal (évaluateur)"</Bouton>
            })}
        </li>
    }
}

#[component]
fn NouvelleSituation(epreuve: Uuid, rep: Repertoire, ecriture: Ecriture) -> impl IntoView {
    let genre = RwSignal::new("ccf".to_string());
    let libelle = RwSignal::new(String::new());
    let discipline = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("09:00".to_string());
    let grille = RwSignal::new(String::new());
    let e1 = RwSignal::new(String::new());
    let e2 = RwSignal::new(String::new());
    let remplace = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let o = options(&rep.personnel, Some("—"));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ev_l: Vec<Uuid> = [e1, e2]
            .iter()
            .filter_map(|e| e.get_untracked().parse().ok())
            .collect();
        let (g, l, d, j, h, gr, r) = (
            genre.get_untracked(),
            libelle.get_untracked(),
            discipline.get_untracked(),
            jour.get_untracked(),
            heure.get_untracked(),
            grille.get_untracked(),
            remplace.get_untracked(),
        );
        match valider_situation(&SaisieSituation {
            genre: &g,
            libelle: &l,
            discipline: &d,
            jour: &j,
            heure: &h,
            grille: &gr,
            evaluateurs: &ev_l,
            remplace: &r,
        }) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_ccf_situation_creer(epreuve, &n)
                        .await?;
                    Ok("Situation créée.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Nouvelle situation"</h3>
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="exa-ns-genre" libelle="Type" valeur=genre options=options_genre()/>
            <ChampTexte id="exa-ns-lib" libelle="Intitulé" valeur=libelle requis=true/>
            <ChampTexte id="exa-ns-disc" libelle="Discipline (code, ex. eps)" valeur=discipline requis=true/>
            <ChampTexte id="exa-ns-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id="exa-ns-heure" libelle="Heure (Paris)" valeur=heure genre="time" requis=true/>
            <ZoneTexte id="exa-ns-grille" libelle="Grille : un critère par ligne, « libellé ; maximum »" valeur=grille requis=true/>
            <Selection id="exa-ns-e1" libelle="Évaluateur 1 (habilité)" valeur=e1 options=o.clone() requis=true/>
            <Selection id="exa-ns-e2" libelle="Évaluateur 2 (facultatif)" valeur=e2 options=o/>
            <ChampTexte id="exa-ns-rempl" libelle="Identifiant de la situation remplacée (absence justifiée)" valeur=remplace/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer la situation"</Bouton>
        </form>
    }
}

#[component]
fn Habilitations(rep: Repertoire) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_ccf_habilitations().await }
    });
    let personne = RwSignal::new(String::new());
    let discipline = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let o = options(&rep.personnel, Some("—"));
    let pers = rep.personnel.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(u) = personne.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez la personne.".into()));
            return;
        };
        match valider_habilitation(
            &discipline.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok((d, a, b)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session_web::client()
                        .examens_ccf_habilitation_ajouter(u, &d, a, b)
                        .await?;
                    Ok("Habilitation enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <h3 class="vs-section-titre">"Habilitations au CCF (direction)"</h3>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des habilitations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune habilitation"/> }.into_any(),
            Some(Ok(l)) => {
                let pers = pers.clone();
                view! { <ul class="jvs-liste">{l.into_iter().map(|h| view! {
                    <li class="jvs-ligne">{format!("{} · {} · du {}{}", nom(&pers, h.user_id), h.discipline, h.valide_du,
                        h.valide_au.map(|a| format!(" au {a}")).unwrap_or_default())}</li>
                }).collect_view()}</ul> }.into_any()
            }
        }}
        <form class="exa-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="exa-hab-pers" libelle="Personne" valeur=personne options=o requis=true/>
            <ChampTexte id="exa-hab-disc" libelle="Discipline (code, ex. eps)" valeur=discipline requis=true/>
            <ChampTexte id="exa-hab-du" libelle="Valide du" valeur=du genre="date" requis=true/>
            <ChampTexte id="exa-hab-au" libelle="au (facultatif)" valeur=au genre="date"/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Habiliter"</Bouton>
        </form>
    }
}
