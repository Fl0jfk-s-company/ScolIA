//! La nuit à l'internat : suivi d'un cas et organisation (socle 41, lot I2).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Un cas : procédure, lieux vérifiés, numéros, issue | `/web/internat/cas/:id` | `internat.lire` ou `internat.appel` |
//! | Procédure, listes d'appel, nuits exceptionnelles, retraits, transmission du matin | `/web/internat/organisation` | `internat.gerer` |
//!
//! Le serveur juge les droits, les bornes et les élèves protégés (jamais nommés, numéros masqués).

use chrono::{Duration, NaiveDate};
use ent_types::internat_nuit::{
    CasEtapeSaisieDto, CasIssueSaisieDto, CasVueDto, ListeDto, ListeSaisieDto,
    NuitExceptionnelleSaisieDto, ProcedureEtapeSaisieDto, ProcedureSaisieDto, RetraitSaisieDto,
};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{libelle_nature_cas, nom_cas};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

const LIEUX: [(&str, &str); 6] = [
    ("chambre", "Chambre"),
    ("sanitaires", "Sanitaires"),
    ("etude", "Étude"),
    ("infirmerie", "Infirmerie"),
    ("autre_zone", "Autre zone"),
    ("exterieur", "Extérieur"),
];

const ISSUES: [(&str, &str); 4] = [
    ("retrouve", "Retrouvé"),
    ("rentre_famille", "Rentré dans sa famille"),
    ("autorite_saisie", "Autorités saisies"),
    ("annule_erreur", "Signalé par erreur"),
];

const APPELES: [(&str, &str); 5] = [
    ("aucun", "Personne"),
    ("astreinte", "L'astreinte"),
    ("titulaires", "Les responsables légaux"),
    ("direction", "La direction"),
    ("secours", "Les secours"),
];

const MOTIFS_NUIT: [(&str, &str); 6] = [
    ("examen", "Examen"),
    ("accueil_weekend", "Accueil de fin de semaine"),
    ("intemperies", "Intempéries"),
    ("delai_accorde", "Délai accordé"),
    ("decision_direction", "Décision de la direction"),
    ("autre", "Autre"),
];

const MOTIFS_RETRAIT: [(&str, &str); 8] = [
    ("absence_annoncee", "Absence annoncée"),
    ("sortie", "Sortie"),
    ("mobilite", "Mobilité"),
    ("stage", "Stage"),
    ("sejour_scolaire", "Séjour scolaire"),
    ("exclusion_internat", "Exclusion de l'internat"),
    ("fermeture", "Fermeture"),
    ("sante", "Santé"),
];

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn libelle_de<'a>(liste: &[(&'a str, &'a str)], code: &'a str) -> &'a str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

fn date_saisie(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Les étapes saisies, ligne par ligne : « libellé », délai en minutes, qui appeler. `None` si une ligne
/// est incomplète.
fn etapes_saisies(lignes: &[(String, String, String)]) -> Option<Vec<ProcedureEtapeSaisieDto>> {
    lignes
        .iter()
        .filter(|(libelle, _, _)| !libelle.trim().is_empty())
        .enumerate()
        .map(|(i, (libelle, delai, appelle))| {
            Some(ProcedureEtapeSaisieDto {
                code: format!("etape_{}", i + 1),
                libelle: libelle.trim().to_string(),
                delai_minutes: delai.trim().parse().ok()?,
                appelle: appelle.clone(),
            })
        })
        .collect()
}

// ───────────────────────────────────── Un cas ─────────────────────────────────────

/// Page d'un cas de nuit : `/web/internat/cas/:id`.
#[component]
pub fn PageCasInternat() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    let cas = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().internat_cas_vue(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| cas.refetch()));
    view! {
        <Title text="Cas de la nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Cas de la nuit".to_string()
            sous_titre="Suivez la procédure dans l'ordre et notez ce qui a été vérifié.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match cas.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du cas…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cas.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Cas inconnu" message="Cette adresse ne désigne aucun cas."/> }.into_any(),
            Some(Ok(Some(c))) => view! { <Cas c=c ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// INT-263 : la chronologie d'un cas clos, relue puis transmise à la direction.
#[component]
fn CompteRendu(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let texte = RwSignal::new(None::<String>);
    let voir = Callback::new(move |_| {
        leptos::task::spawn_local(async move {
            match session::client().internat_cas_compte_rendu(id).await {
                Ok(t) => {
                    let _ = texte.try_set(Some(t));
                }
                Err(e) => ecriture
                    .erreur
                    .set(Some(crate::noyau::ecriture::message_echec(e))),
            }
        });
    });
    view! {
        <h2 class="vs-section-titre">"Compte rendu"</h2>
        <Bouton variante=Variante::Secondaire on_click=voir>"Voir la chronologie"</Bouton>
        {move || texte.get().map(|t| view! { <pre class="msg__corps">{t}</pre> })}
        {move || (texte.get().is_some() && moteur.get().a("internat.appel.valider")).then(|| view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().internat_cas_compte_rendu_transmettre(id).await?;
                Ok("Compte rendu transmis à la direction.".to_string())
            }))>"Transmettre à la direction"</Bouton>
        })}
    }
}

#[component]
fn Cas(c: CasVueDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.cas.id;
    let ouvert = c.cas.issue.is_none();
    let lieu = RwSignal::new("chambre".to_string());
    let issue = RwSignal::new("retrouve".to_string());
    let lieu_issue = RwSignal::new("chambre".to_string());
    let note = RwSignal::new(String::new());
    let intervention = RwSignal::new(String::new());
    let etape = move |etape_id: Option<Uuid>, lieu_code: Option<String>| {
        ecriture.lancer(async move {
            let saisie = CasEtapeSaisieDto {
                etape_id,
                lieu_code,
                note: None,
                fait_le: None,
            };
            session::client().internat_cas_etape(id, &saisie).await?;
            Ok("Noté.".to_string())
        });
    };
    let clore = move |(): ()| {
        let code = issue.get_untracked();
        let saisie = CasIssueSaisieDto {
            lieu_code: (code == "retrouve").then(|| lieu_issue.get_untracked()),
            issue: code,
            confirme_par_personne_id: None,
            numero_intervention: Some(intervention.get_untracked())
                .filter(|n| !n.trim().is_empty()),
            note: Some(note.get_untracked()).filter(|n| !n.trim().is_empty()),
            a: None,
        };
        ecriture.lancer(async move {
            session::client().internat_cas_issue(id, &saisie).await?;
            Ok("Cas clos.".to_string())
        });
    };
    let deja = c
        .lieux_verifies
        .iter()
        .map(|l| libelle_de(&LIEUX, l).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    view! {
        <p><strong>{nom_cas(&c.cas)}</strong> " : " {libelle_nature_cas(&c.cas.nature)} ", nuit du " {date_longue(c.cas.nuit)}</p>
        {c.cas.issue.as_ref().map(|i| view! {
            <p><Badge libelle=format!("Clos : {}", libelle_de(&ISSUES, i)) ton=TonEtat::Ok/> " " {c.issue_note.clone()}</p>
        })}
        {(!ouvert).then(|| view! { <CompteRendu id=id ecriture=ecriture/> })}
        <h2 class="vs-section-titre">"Procédure"</h2>
        <ol class="ui-liste">
            {c.etapes.into_iter().map(|e| {
                let eid = e.id;
                let faite = e.faite_le.is_some();
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{e.libelle}</span>
                            <span class="ui-liste__detail">{format!("Dans les {} minutes, appeler : {}", e.delai_minutes, libelle_de(&APPELES, &e.appelle))}</span>
                        </div>
                        {if faite {
                            view! { <Badge libelle="Fait" ton=TonEtat::Ok/> }.into_any()
                        } else if ouvert {
                            view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| etape(Some(eid), None))>"C'est fait"</Bouton> }.into_any()
                        } else {
                            view! { <Badge libelle="Non fait" ton=TonEtat::Neutre/> }.into_any()
                        }}
                    </li>
                }
            }).collect_view()}
        </ol>
        <h2 class="vs-section-titre">"Numéros"</h2>
        {if c.numeros_masques {
            view! { <p>"Élève protégé : passez par la direction ou le CPE d'astreinte."</p> }.into_any()
        } else if c.numeros_titulaires.is_empty() {
            view! { <p class="texte-attenue">"Aucun numéro de responsable n'est disponible."</p> }.into_any()
        } else {
            view! {
                <ul class="ui-liste">
                    {c.numeros_titulaires.into_iter().map(|n| view! {
                        <li class="ui-liste__element"><span class="ui-liste__principal">{n.libelle}</span><a href=format!("tel:{}", n.numero)>{n.numero.clone()}</a></li>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h2 class="vs-section-titre">"Lieux vérifiés"</h2>
        <p>{if deja.is_empty() { "Aucun pour l'instant.".to_string() } else { deja }}</p>
        {ouvert.then(|| view! {
            <Selection id="cas-lieu" libelle="Lieu vérifié" valeur=lieu options=options(&LIEUX)/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| etape(None, Some(lieu.get_untracked())))>"Noter la vérification"</Bouton>
            </div>
            <h2 class="vs-section-titre">"Clore le cas"</h2>
            <Selection id="cas-issue" libelle="Issue" valeur=issue options=options(&ISSUES)/>
            {move || (issue.get() == "retrouve").then(|| view! {
                <Selection id="cas-issue-lieu" libelle="Retrouvé où" valeur=lieu_issue options=options(&LIEUX)/>
            })}
            {move || (issue.get() == "autorite_saisie").then(|| view! {
                <ChampTexte id="cas-intervention" libelle="Numéro d'intervention" valeur=intervention/>
            })}
            <ChampTexte id="cas-note" libelle="Précision (sans détail de santé)" valeur=note/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(clore)>"Clore"</Bouton>
            </div>
        })}
    }
}

// ───────────────────────────────────── Organiser la nuit ─────────────────────────────────────

/// Page « Organiser la nuit » : `/web/internat/organisation`.
#[component]
pub fn PageOrganisationNuit() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Organiser la nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Organiser la nuit".to_string()
            sous_titre="Transmission du matin, exceptions d'un soir, listes d'appel et procédure en cas d'élève introuvable.".to_string()
        />
        {move || if moteur.get().a("internat.gerer") {
            view! { <Transmission/> <Exceptions/> <Listes/> <Procedure/> }.into_any()
        } else {
            view! { <EtatVide titre="Écran réservé" message="L'organisation de la nuit est tenue par le responsable de l'internat."/> }.into_any()
        }}
    }
}

#[component]
fn Transmission() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let transmettre = move |(): ()| {
        // La nuit transmise le matin est celle de la veille.
        let nuit = aujourdhui() - Duration::days(1);
        ecriture.lancer(async move {
            let t = session::client().internat_transmettre_nuit(nuit).await?;
            Ok(format!(
                "Nuit du {} transmise : {} attendus, {} présents, {} absents, {} cas.",
                date_longue(t.nuit),
                t.nb_attendus,
                t.nb_presents,
                t.nb_absents,
                t.nb_cas
            ))
        });
    };
    view! {
        <h2 class="vs-section-titre">"Transmission du matin"</h2>
        <RetourEcriture ecriture=ecriture/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(transmettre)>"Transmettre la nuit d'hier"</Bouton>
        </div>
    }
}

#[component]
fn Exceptions() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let geste = RwSignal::new("retrait".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif_nuit = RwSignal::new("examen".to_string());
    let motif_retrait = RwSignal::new("absence_annoncee".to_string());
    // Saisie qu'on peut annuler tant qu'on reste sur la page : (nuit exceptionnelle, identifiant, texte).
    let posees = RwSignal::new(Vec::<(bool, Uuid, String)>::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let poser = move |(): ()| {
        let Some((eleve_id, nom)) = eleve.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Choisissez un élève.".to_string()));
            return;
        };
        let Some(debut) = date_saisie(&du.get_untracked()) else {
            ecriture.erreur.set(Some("Indiquez la nuit.".to_string()));
            return;
        };
        if geste.get_untracked() == "ajout" {
            let saisie = NuitExceptionnelleSaisieDto {
                eleve_id,
                nuit: debut,
                motif_code: motif_nuit.get_untracked(),
            };
            ecriture.lancer(async move {
                let n = session::client()
                    .internat_nuit_exceptionnelle(&saisie)
                    .await?;
                let texte = format!("{nom} accueilli la nuit du {}", date_longue(n.nuit));
                posees.update(|p| p.push((true, n.id, texte)));
                Ok("Nuit exceptionnelle posée.".to_string())
            });
        } else {
            let saisie = RetraitSaisieDto {
                eleve_id,
                du_nuit: debut,
                au_nuit: date_saisie(&au.get_untracked()).unwrap_or(debut),
                motif_code: motif_retrait.get_untracked(),
            };
            ecriture.lancer(async move {
                let r = session::client().internat_retrait(&saisie).await?;
                let texte = format!("{nom} non attendu à partir du {}", date_longue(r.du_nuit));
                posees.update(|p| p.push((false, r.id, texte)));
                Ok("Élève retiré de l'attendu.".to_string())
            });
        }
    };
    view! {
        <h2 class="vs-section-titre">"Exception d'un soir"</h2>
        <RetourEcriture ecriture=ecriture/>
        <ChoixEleve id="nuit-eleve".to_string() choisi=eleve/>
        <Selection id="nuit-geste" libelle="Geste" valeur=geste options=options(&[("retrait", "Ne pas l'attendre"), ("ajout", "L'accueillir une nuit de plus")])/>
        <ChampTexte id="nuit-du" libelle="Nuit (date du soir)" valeur=du genre="date"/>
        {move || if geste.get() == "ajout" {
            view! { <Selection id="nuit-motif" libelle="Motif" valeur=motif_nuit options=options(&MOTIFS_NUIT)/> }.into_any()
        } else {
            view! {
                <ChampTexte id="nuit-au" libelle="Jusqu'à la nuit du (facultatif)" valeur=au genre="date"/>
                <Selection id="nuit-motif-retrait" libelle="Motif" valeur=motif_retrait options=options(&MOTIFS_RETRAIT)/>
            }.into_any()
        }}
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(poser)>"Enregistrer"</Bouton>
        </div>
        <ul class="ui-liste">
            {move || posees.get().into_iter().map(|(exceptionnelle, id, texte)| view! {
                <li class="ui-liste__element">
                    <span class="ui-liste__principal">{texte}</span>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().internat_annuler_saisie_nuit(exceptionnelle, id).await?;
                            posees.update(|p| p.retain(|x| x.1 != id));
                            Ok("Saisie annulée.".to_string())
                        });
                    })>"Annuler"</Bouton>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Listes() -> impl IntoView {
    let listes = LocalResource::new(|| async { session::client().internat_listes().await });
    let chambres = LocalResource::new(|| async { session::client().chambres_internat().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| listes.refetch()));
    view! {
        <h2 class="vs-section-titre">"Listes d'appel"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match (listes.get(), chambres.get()) {
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| listes.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| chambres.refetch())/> }.into_any(),
            (Some(Ok(l)), Some(Ok(c))) => {
                let chambres: Vec<(Uuid, String)> = c.into_iter().map(|c| (c.id, format!("{} {}", c.batiment, c.code))).collect();
                view! {
                    {l.into_iter().map(|liste| view! { <Liste liste=Some(liste) chambres=chambres.clone() ecriture=ecriture/> }).collect_view()}
                    <Liste liste=None chambres=chambres ecriture=ecriture/>
                }.into_any()
            }
            _ => view! { <Squelette lignes=2 libelle="Chargement des listes…"/> }.into_any(),
        }}
    }
}

#[component]
fn Liste(
    liste: Option<ListeDto>,
    chambres: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = liste.as_ref().map(|l| l.id);
    let actif = liste.as_ref().is_none_or(|l| l.actif);
    let confie = liste.as_ref().and_then(|l| l.confie_a_user_id);
    let libelle = RwSignal::new(
        liste
            .as_ref()
            .map(|l| l.libelle.clone())
            .unwrap_or_default(),
    );
    let cle = id.map_or_else(|| "neuve".to_string(), |i| i.to_string());
    let choisies: Vec<(Uuid, String, RwSignal<bool>)> = chambres
        .into_iter()
        .map(|(cid, nom)| {
            let cochee = liste.as_ref().is_some_and(|l| l.chambre_ids.contains(&cid));
            (cid, nom, RwSignal::new(cochee))
        })
        .collect();
    let lues = choisies.clone();
    // `garder` vaut faux pour retirer la liste, vrai pour l'enregistrer.
    let enregistrer = move |garder: bool| {
        let saisie = ListeSaisieDto {
            libelle: libelle.get_untracked(),
            chambre_ids: lues
                .iter()
                .filter(|c| c.2.get_untracked())
                .map(|c| c.0)
                .collect(),
            confie_a_user_id: confie,
        };
        ecriture.lancer(async move {
            match id {
                Some(id) => {
                    session::client()
                        .internat_liste_modifier(id, &saisie, garder)
                        .await?
                }
                None => session::client().internat_liste_creer(&saisie).await?,
            };
            Ok(if garder {
                "Liste enregistrée.".to_string()
            } else {
                "Liste retirée.".to_string()
            })
        });
    };
    let retirer = enregistrer.clone();
    let titre = liste
        .as_ref()
        .map_or_else(|| "Nouvelle liste".to_string(), |l| l.libelle.clone());
    view! {
        <details>
            <summary>{titre} {(!actif).then(|| view! { " " <Badge libelle="Retirée" ton=TonEtat::Neutre/> })}</summary>
            <ChampTexte id=format!("liste-{cle}") libelle="Nom de la liste" valeur=libelle/>
            {choisies.into_iter().map(|(cid, nom, coche)| view! {
                <Case id=format!("liste-{cle}-{cid}") libelle=nom coche=coche/>
            }).collect_view()}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| enregistrer(true))>"Enregistrer"</Bouton>
                {(id.is_some() && actif).then(|| view! {
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| retirer(false))>"Retirer"</Bouton>
                })}
            </div>
        </details>
    }
}

#[component]
fn Procedure() -> impl IntoView {
    let procedure = LocalResource::new(|| async { session::client().internat_procedure().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| procedure.refetch()));
    view! {
        <h2 class="vs-section-titre">"Procédure « élève introuvable »"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match procedure.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la procédure…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| procedure.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Etapes version=p.version etapes=p.etapes ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Etapes(version: i32, etapes: Vec<ProcedureEtapeSaisieDto>, ecriture: Ecriture) -> impl IntoView {
    // Une ligne vide de plus permet d'ajouter une étape ; une ligne sans libellé est ignorée.
    let mut initiales: Vec<(String, String, String)> = etapes
        .into_iter()
        .map(|e| (e.libelle, e.delai_minutes.to_string(), e.appelle))
        .collect();
    initiales.push((String::new(), "15".to_string(), "aucun".to_string()));
    initiales.push((String::new(), "30".to_string(), "aucun".to_string()));
    let lignes: Vec<(RwSignal<String>, RwSignal<String>, RwSignal<String>)> = initiales
        .into_iter()
        .map(|(l, d, a)| (RwSignal::new(l), RwSignal::new(d), RwSignal::new(a)))
        .collect();
    let lues = lignes.clone();
    let publier = move |(): ()| {
        let saisies: Vec<(String, String, String)> = lues
            .iter()
            .map(|(l, d, a)| (l.get_untracked(), d.get_untracked(), a.get_untracked()))
            .collect();
        let Some(etapes) = etapes_saisies(&saisies) else {
            ecriture
                .erreur
                .set(Some("Le délai s'écrit en minutes.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            let p = session::client()
                .internat_procedure_publier(&ProcedureSaisieDto { etapes })
                .await?;
            Ok(format!("Procédure publiée (version {}).", p.version))
        });
    };
    view! {
        <p class="texte-attenue">{format!("Version {version} en vigueur. Les cas déjà ouverts gardent la leur.")}</p>
        {lignes.into_iter().enumerate().map(|(i, (libelle, delai, appelle))| view! {
            <fieldset>
                <legend>{format!("Étape {}", i + 1)}</legend>
                <ChampTexte id=format!("etape-{i}-libelle") libelle="Ce qu'il faut faire" valeur=libelle/>
                <ChampTexte id=format!("etape-{i}-delai") libelle="Délai en minutes depuis l'ouverture" valeur=delai genre="number"/>
                <Selection id=format!("etape-{i}-appelle") libelle="Qui appeler" valeur=appelle options=options(&APPELES)/>
            </fieldset>
        }).collect_view()}
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(publier)>"Publier la procédure"</Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_etapes_sans_libelle_sont_ignorees_et_numerotees_dans_l_ordre() {
        let l = |a: &str, b: &str| (a.to_string(), b.to_string(), "astreinte".to_string());
        let e = etapes_saisies(&[l("Chercher", "0"), l("  ", "x"), l("Appeler", "15")])
            .expect("saisie valide");
        assert_eq!(e.len(), 2);
        assert_eq!(e[1].code, "etape_2");
        assert_eq!(e[1].delai_minutes, 15);
        assert!(etapes_saisies(&[l("Chercher", "bientôt")]).is_none());
    }

    #[test]
    fn un_code_inconnu_reste_affiche() {
        assert_eq!(libelle_de(&ISSUES, "retrouve"), "Retrouvé");
        assert_eq!(libelle_de(&ISSUES, "autre"), "autre");
    }
}
