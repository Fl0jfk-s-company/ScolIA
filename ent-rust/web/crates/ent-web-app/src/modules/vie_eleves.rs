//! Socle 46, lot DEM8 : `/web/mes-projets` (élèves élus) et `/web/instances/vie-eleves` (vie scolaire et direction :
//! projets, réponses sous 30 jours, formation des délégués, absences pour mandat). Le serveur juge droits et règles.

use chrono::Days;
use ent_web_api::{ProjetEleves, SuiviProjets};
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::modules::instances::date_saisie;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_MES_PROJETS: &str = "/web/mes-projets";
pub const ADRESSE_VIE_ELEVES: &str = "/web/instances/vie-eleves";

pub fn libelle_etat_projet(etat: &str) -> &'static str {
    match etat {
        "depose" => "Déposé",
        "vote_instance" => "Avis donné",
        "transmis_ca" => "Inscrit au conseil d'administration",
        "accepte" => "Accepté",
        "refuse" => "Refusé",
        "realise" => "Réalisé",
        "abandonne" => "Abandonné",
        _ => "État à préciser",
    }
}

fn poster(ecr: Ecriture, chemin: String, corps: Value, message: &'static str) {
    ecr.lancer(async move {
        session::client().post_json(&chemin, corps).await?;
        Ok(message.to_string())
    });
}

/// Ce qu'on lit d'un projet, côté élève comme côté adultes.
#[component]
fn Projet(p: ProjetEleves) -> impl IntoView {
    view! {
        <p><strong>{p.titre.clone()}</strong>" "
            <Badge libelle=libelle_etat_projet(&p.etat) ton=TonEtat::Info/>
            {p.en_retard.then(|| view! { " " <Badge libelle="Réponse en retard" ton=TonEtat::Mal/> })}
        </p>
        <p>{format!("{} · déposé par {} le {} · réponse attendue au plus tard le {}",
            p.instance_libelle, p.porteur_nom, p.depose_le.format("%d/%m/%Y"), p.echeance.format("%d/%m/%Y"))}</p>
        <p style="white-space:pre-line">{p.description.clone()}</p>
        {p.porteurs_texte.clone().map(|t| view! { <p>{format!("Avec : {t}")}</p> })}
        {p.avis_favorable.map(|f| view! { <p>{format!("Avis de l'instance : {}{}", if f { "favorable" } else { "défavorable" },
            p.avis.clone().map(|a| format!(" ({a})")).unwrap_or_default())}</p> })}
        {p.transmis_le.map(|d| view! { <p>{format!("Inscrit à l'ordre du jour du conseil d'administration le {}", d.format("%d/%m/%Y"))}</p> })}
        {p.reponse.clone().map(|r| view! { <p style="white-space:pre-line">{format!("Réponse{} : {r}",
            p.repondu_le.map(|d| format!(" du {}", d.format("%d/%m/%Y"))).unwrap_or_default())}</p> })}
    }
}

// ───────────────────────────── Élèves ─────────────────────────────

#[component]
pub fn PageMesProjets() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().mes_projets_eleves().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Mes projets"/>
        <EnTetePage
            surtitre="Vie lycéenne et collégienne".to_string()
            titre="Mes projets".to_string()
            sous_titre="Proposez un projet : vous recevez une réponse datée sous 30 jours.".to_string()
        />
        <RetourEcriture ecriture=ecr/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => view! {
                {(!d.depot_possible.is_empty()).then(|| {
                    let options: Vec<(String, String)> = d.depot_possible.iter().map(|c| (c.id.to_string(), c.libelle.clone())).collect();
                    view! { <FormProjet options=options ecr=ecr/> }
                })}
                <section class="fgc-section" aria-label="Projets">
                    <h2 class="vs-section-titre">"Projets"</h2>
                    {if d.projets.is_empty() {
                        view! { <EtatVide titre="Aucun projet" message="Les projets de vos conseils apparaissent ici."/> }.into_any()
                    } else {
                        view! { <ul class="jvs-liste">{d.projets.into_iter().map(|p| view! { <li class="pile carte"><Projet p=p/></li> }).collect_view()}</ul> }.into_any()
                    }}
                </section>
                {(!d.formations.is_empty()).then(|| view! {
                    <section class="fgc-section" aria-label="Formations">
                        <h2 class="vs-section-titre">"Mes formations de délégué"</h2>
                        <ul class="jvs-liste">{d.formations.iter().map(|f| view! {
                            <li>{format!("{} : {} à {}", f.intitule, f.date_formation.format("%d/%m/%Y"), f.heure)}</li>
                        }).collect_view()}</ul>
                    </section>
                })}
            }.into_any(),
        }}
    }
}

#[component]
fn FormProjet(options: Vec<(String, String)>, ecr: Ecriture) -> impl IntoView {
    let instance = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let titre = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let porteurs = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(i) = instance.get_untracked().parse::<Uuid>() else {
            return erreur.set(Some("Choisissez le conseil.".into()));
        };
        if titre.get_untracked().trim().is_empty() || description.get_untracked().trim().is_empty()
        {
            return erreur.set(Some("Donnez un titre et décrivez le projet.".into()));
        }
        erreur.set(None);
        poster(
            ecr,
            "/mes-projets-eleves".into(),
            json!({ "instance_id": i, "titre": titre.get_untracked(), "description": description.get_untracked(),
                    "porteurs_texte": porteurs.get_untracked() }),
            "Projet déposé.",
        );
    };
    view! {
        <details>
            <summary>"Déposer un projet"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="pj-instance" libelle="Conseil" valeur=instance options=options/>
                <ChampTexte id="pj-titre" libelle="Titre" valeur=titre requis=true/>
                <ZoneTexte id="pj-description" libelle="Description" valeur=description requis=true/>
                <ChampTexte id="pj-porteurs" libelle="Autres porteurs (facultatif)" valeur=porteurs/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Déposer"</Bouton></div>
            </form>
        </details>
    }
}

// ───────────────────────────── Vie scolaire et direction ─────────────────────────────

#[component]
pub fn PageVieEleves() -> impl IntoView {
    view! {
        <Title text="Vie des élèves"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Projets, formation des délégués et mandats".to_string()
            sous_titre="Réponses aux projets sous 30 jours, délégués formés, absences pour mandat.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <ProjetsSuivi/>
        <Formation/>
        <AbsencesMandat/>
    }
}

#[component]
fn ProjetsSuivi() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().projets_eleves().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <section class="fgc-section" aria-label="Projets des élèves">
            <h2 class="vs-section-titre">"Projets des élèves"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(SuiviProjets { projets, .. })) if projets.is_empty() => {
                    view! { <EtatVide titre="Aucun projet" message="Les élèves élus au CVL ou au CVC déposent leurs projets."/> }.into_any()
                }
                Some(Ok(SuiviProjets { projets, seances_ca })) => {
                    let mut seances = vec![(String::new(), "Choisir une séance…".to_string())];
                    seances.extend(seances_ca.iter().map(|s| (s.id.to_string(), s.libelle.clone())));
                    view! { <ul class="jvs-liste">{projets.into_iter().map(|p| {
                        let seances = seances.clone();
                        view! {
                            <li class="pile carte">
                                <Projet p=p.clone()/>
                                <Traitement p=p seances=seances ecr=ecr/>
                            </li>
                        }
                    }).collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

/// L'étape suivante d'un projet : avis, transmission au CA, réponse, suite.
#[component]
fn Traitement(p: ProjetEleves, seances: Vec<(String, String)>, ecr: Ecriture) -> impl IntoView {
    let base = format!("/vie-eleves/projets/{}", p.id);
    let id = p.id;
    let ouvert = ["depose", "vote_instance", "transmis_ca"].contains(&p.etat.as_str());
    let avis = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let seance = RwSignal::new(String::new());
    let noter = {
        let base = base.clone();
        move |favorable: bool| {
            poster(
                ecr,
                format!("{base}/avis"),
                json!({ "favorable": favorable, "avis": avis.get_untracked() }),
                "Avis enregistré.",
            );
        }
    };
    let repondre = {
        let base = base.clone();
        move |accepte: bool| {
            poster(
                ecr,
                format!("{base}/reponse"),
                json!({ "accepte": accepte, "motif": motif.get_untracked() }),
                "Réponse envoyée.",
            );
        }
    };
    let transmettre = {
        let base = base.clone();
        move |_| {
            if let Ok(s) = seance.get_untracked().parse::<Uuid>() {
                poster(
                    ecr,
                    format!("{base}/transmission"),
                    json!({ "seance_id": s }),
                    "Projet inscrit à l'ordre du jour.",
                );
            }
        }
    };
    let suite = {
        let base = base.clone();
        move |etat: &'static str| {
            poster(
                ecr,
                format!("{base}/suite"),
                json!({ "etat": etat }),
                "Suivi enregistré.",
            )
        }
    };
    view! {
        {["depose", "vote_instance"].contains(&p.etat.as_str()).then(|| {
            let (oui, non) = (noter.clone(), noter.clone());
            view! {
                <details><summary>"Noter l'avis de l'instance"</summary>
                    <ChampTexte id=format!("avis-{id}") libelle="Commentaire (facultatif)" valeur=avis/>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| oui(true)>"Avis favorable"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| non(false)>"Avis défavorable"</Bouton>
                </details>
            }
        })}
        {(p.etat == "vote_instance" && p.avis_favorable == Some(true)).then(|| view! {
            <details><summary>"Inscrire au conseil d'administration"</summary>
                <Selection id=format!("ca-{id}") libelle="Séance" valeur=seance options=seances/>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=transmettre>"Inscrire à l'ordre du jour"</Bouton>
            </details>
        })}
        {ouvert.then(|| {
            let (oui, non) = (repondre.clone(), repondre.clone());
            view! {
                <details><summary>"Répondre aux élèves"</summary>
                    <ZoneTexte id=format!("rep-{id}") libelle="Réponse motivée" valeur=motif requis=true/>
                    <Bouton en_cours=ecr.en_cours on:click=move |_| oui(true)>"Accepter"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| non(false)>"Refuser"</Bouton>
                </details>
            }
        })}
        {(p.etat == "accepte").then(|| {
            let (fait, stop) = (suite.clone(), suite.clone());
            view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| fait("realise")>"Marquer réalisé"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| stop("abandonne")>"Abandonner"</Bouton>
                </div>
            }
        })}
    }
}

#[component]
fn Formation() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>((
            c.formations_delegues().await?,
            c.delegues_formation().await?,
        ))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let choisie = RwSignal::new(String::new());
    let intitule = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let heure = RwSignal::new("10:00".to_string());
    let lieu = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = date_saisie(&date.get_untracked()) else {
            return erreur.set(Some("Date attendue au format AAAA-MM-JJ.".into()));
        };
        let h = heure.get_untracked();
        if h.len() != 5 {
            return erreur.set(Some("Heure au format HH:MM.".into()));
        }
        erreur.set(None);
        poster(
            ecr,
            "/vie-eleves/formations".into(),
            json!({ "intitule": intitule.get_untracked(), "date_formation": d, "heure": format!("{h}:00"), "lieu": lieu.get_untracked() }),
            "Formation créée.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Formation des délégués">
            <h2 class="vs-section-titre">"Formation des délégués"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((formations, delegues))) => {
                    let mut options = vec![(String::new(), "Choisir une formation…".to_string())];
                    options.extend(formations.iter().map(|f| (f.id.to_string(),
                        format!("{} du {} ({} présent(s))", f.intitule, f.date_formation.format("%d/%m/%Y"), f.presents))));
                    let formes = delegues.iter().filter(|d| d.forme).count();
                    view! {
                        <p>{format!("{formes} élève(s) formé(s) sur {} en mandat.", delegues.len())}</p>
                        <Selection id="fo-choix" libelle="Formation dont noter les présences" valeur=choisie options=options/>
                        {if delegues.is_empty() {
                            view! { <EtatVide titre="Aucun élève en mandat" message="Les mandats s'ouvrent avec les élections."/> }.into_any()
                        } else {
                            view! {
                                <table class="fgc-tableau">
                                    <caption>"Élèves en mandat et formation"</caption>
                                    <thead><tr><th scope="col">"Élève"</th><th scope="col">"Mandats"</th><th scope="col">"Formation"</th><th scope="col">"Présence"</th></tr></thead>
                                    <tbody>{delegues.into_iter().map(|d| {
                                        let mandat = d.mandat_id;
                                        let noter = move |present: bool| {
                                            if let Ok(f) = choisie.get_untracked().parse::<Uuid>() {
                                                poster(ecr, format!("/vie-eleves/formations/{f}/presences"),
                                                    json!({ "presences": [{ "mandat_id": mandat, "present": present }] }), "Présence enregistrée.");
                                            }
                                        };
                                        view! {
                                            <tr>
                                                <td>{d.nom.clone()}</td>
                                                <td>{d.instances.clone()}</td>
                                                <td>{if d.forme { "Formé" } else { "À former" }}</td>
                                                <td>
                                                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| noter(true)>"Présent"</Bouton>
                                                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| noter(false)>"Absent"</Bouton>
                                                </td>
                                            </tr>
                                        }
                                    }).collect_view()}</tbody>
                                </table>
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
            <details>
                <summary>"Planifier une formation"</summary>
                <form class="fgc-formulaire" on:submit=creer novalidate=true>
                    <ChampTexte id="fo-intitule" libelle="Intitulé" valeur=intitule requis=true/>
                    <ChampTexte id="fo-date" libelle="Date" valeur=date aide="AAAA-MM-JJ" requis=true/>
                    <ChampTexte id="fo-heure" libelle="Heure" valeur=heure aide="HH:MM" requis=true/>
                    <ChampTexte id="fo-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Créer"</Bouton></div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn AbsencesMandat() -> impl IntoView {
    // Deux semaines avant et après aujourd'hui.
    let lignes = LocalResource::new(|| async {
        let jour = aujourdhui();
        let du = jour.checked_sub_days(Days::new(14)).unwrap_or(jour);
        let au = jour.checked_add_days(Days::new(14)).unwrap_or(jour);
        session::client().absences_mandat(du, au).await
    });
    view! {
        <section class="fgc-section" aria-label="Absences pour mandat">
            <h2 class="vs-section-titre">"Élèves en réunion au titre d'un mandat"</h2>
            <p>"La justification est proposée, jamais faite d'office : elle se décide dans le suivi des absences."</p>
            <p><a href=crate::noyau::navigation::ASSIDUITE>"Ouvrir le suivi des absences"</a></p>
            {move || match lignes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune réunion" message="Aucune réunion d'élève élu sur la période."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <table class="fgc-tableau">
                        <caption>"Réunions des élèves élus, deux semaines avant et après aujourd'hui"</caption>
                        <thead><tr><th scope="col">"Jour"</th><th scope="col">"Élève"</th><th scope="col">"Réunion"</th><th scope="col">"Absence"</th></tr></thead>
                        <tbody>{l.into_iter().map(|a| view! {
                            <tr>
                                <td>{format!("{} à {}", a.jour.format("%d/%m/%Y"), a.heure)}</td>
                                <td>{a.eleve_nom.clone()}</td>
                                <td>{a.motif_mandat.clone()}</td>
                                <td>{if a.justification_proposee {
                                    view! { <Badge libelle="Justification proposée : mandat" ton=TonEtat::Avertissement/> }.into_any()
                                } else {
                                    match a.absence_statut.as_deref() {
                                        Some("justifiee") => "Justifiée",
                                        Some("refusee") => "Justification refusée",
                                        Some(_) => "À vérifier",
                                        None => "Aucune saisie",
                                    }.into_any()
                                }}</td>
                            </tr>
                        }).collect_view()}</tbody>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}
