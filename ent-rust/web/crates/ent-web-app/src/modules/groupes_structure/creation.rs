//! Création des groupes (socle 5, lot S6) : un groupe à la main, les groupes d'un enseignement, les deux
//! demi-groupes d'une classe, le dédoublement d'un groupe trop grand et la mise à jour d'un groupe d'après les
//! enseignements suivis. Tout ce qui touche des élèves s'affiche d'abord, puis se confirme.

use ent_types::structure_groupes::GroupeDto;
use ent_web_api::{Dedoublement, Generation, PropositionsGroupe};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use uuid::Uuid;

use super::modele::NATURES;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

type Choix = Vec<(Uuid, String, RwSignal<bool>)>;

fn coches(c: StoredValue<Choix>) -> Vec<Uuid> {
    c.with_value(|l| {
        l.iter()
            .filter(|(_, _, k)| k.get_untracked())
            .map(|(i, _, _)| *i)
            .collect()
    })
}

#[component]
pub(super) fn SectionCreation(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let classes = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => session::client()
                    .classes_annee(id, aujourdhui())
                    .await
                    .unwrap_or_default(),
                None => Vec::new(),
            }
        }
    });
    view! {
        <details class="ra-section">
            <summary>"Créer ou mettre à jour des groupes"</summary>
            {move || classes.get().map(|l| {
                let choix: Vec<(Uuid, String)> = l.iter().map(|c| (c.id, c.code.clone())).collect();
                view! {
                    <NouveauGroupe annee=annee classes=choix.clone() ecriture=ecriture/>
                    <GroupesDUnEnseignement annee=annee classes=choix.clone() ecriture=ecriture/>
                    <DemiGroupes classes=choix ecriture=ecriture/>
                    <Ajustements annee=annee ecriture=ecriture/>
                }
            })}
        </details>
    }
}

fn cases(classes: &[(Uuid, String)]) -> StoredValue<Choix> {
    StoredValue::new(
        classes
            .iter()
            .map(|(i, c)| (*i, c.clone(), RwSignal::new(false)))
            .collect(),
    )
}

#[component]
fn CasesClasses(choix: StoredValue<Choix>, prefixe: &'static str) -> impl IntoView {
    view! {
        <fieldset>
            <legend>"Classes concernées"</legend>
            {choix.with_value(|l| l.iter().map(|(i, code, k)| view! {
                <Case id=format!("{prefixe}-{i}") libelle=code.clone() coche=*k/>
            }).collect_view())}
        </fieldset>
    }
}

#[component]
fn NouveauGroupe(
    annee: RwSignal<String>,
    classes: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let choix = cases(&classes);
    let (code, libelle, nature, capacite) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("enseignement".to_string()),
        RwSignal::new(String::new()),
    );
    let creer = move |_| {
        let c = code.get_untracked().trim().to_string();
        let Ok(annee_id) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        if c.is_empty() {
            ecriture
                .erreur
                .set(Some("Donnez un code au groupe.".to_string()));
            return;
        }
        let cap = capacite.get_untracked().trim().parse::<i32>().ok();
        let l = libelle.get_untracked().trim().to_string();
        let corps = json!({
            "code": c,
            "libelle": (!l.is_empty()).then_some(l),
            "nature": nature.get_untracked(),
            "classes": coches(choix),
            "capacite": cap,
            "annee_id": annee_id,
        });
        ecriture.lancer(async move {
            session::client().creer_groupe_structure(corps).await?;
            Ok("Groupe créé.".to_string())
        });
    };
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <h3>"Un groupe"</h3>
        <ChampTexte id="grc-code" libelle="Code" valeur=code/>
        <ChampTexte id="grc-libelle" libelle="Libellé (facultatif)" valeur=libelle/>
        <Selection id="grc-nature" libelle="Nature" valeur=nature options=natures/>
        <ChampTexte id="grc-capacite" libelle="Places (facultatif)" valeur=capacite genre="number"/>
        <CasesClasses choix=choix prefixe="grc"/>
        <Bouton on_click=Callback::new(creer) en_cours=ecriture.en_cours>"Créer le groupe"</Bouton>
    }
}

#[component]
fn GroupesDUnEnseignement(
    annee: RwSignal<String>,
    classes: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let choix = cases(&classes);
    let offres = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move {
            session::client()
                .offres_structure(id)
                .await
                .unwrap_or_default()
        }
    });
    let offre = RwSignal::new(String::new());
    let mode = RwSignal::new("par_classe".to_string());
    let apercu = RwSignal::new(None::<Generation>);
    let erreur = RwSignal::new(None::<String>);
    let corps = move |ecrire: bool| {
        offre.get_untracked().parse::<Uuid>().ok().map(|o| {
            json!({ "offre_id": o, "classes": coches(choix), "mode": mode.get_untracked(), "ecrire": ecrire })
        })
    };
    let voir = move |_| {
        let Some(c) = corps(false) else {
            erreur.set(Some("Choisissez l'enseignement.".to_string()));
            return;
        };
        erreur.set(None);
        spawn_local(async move {
            match session::client().generer_groupes(c).await {
                Ok(g) => apercu.set(Some(g)),
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    let confirmer = move |_| {
        let Some(c) = corps(true) else {
            return;
        };
        apercu.set(None);
        ecriture.lancer(async move {
            let g = session::client().generer_groupes(c).await?;
            Ok(format!("{} groupe(s) créé(s).", g.crees.len()))
        });
    };
    view! {
        <h3>"Les groupes d'un enseignement"</h3>
        {move || offres.get().map(|l| {
            let mut o = vec![(String::new(), "Choisir un enseignement…".to_string())];
            o.extend(l.into_iter().filter(|x| x.public_type == "groupe").map(|x| (x.id.to_string(), x.libelle)));
            view! { <Selection id="grg-offre" libelle="Enseignement" valeur=offre options=o/> }
        })}
        <Selection id="grg-mode" libelle="Répartition" valeur=mode options=vec![
            ("par_classe".to_string(), "Un groupe par classe".to_string()),
            ("regroupe".to_string(), "Un seul groupe pour toutes les classes".to_string()),
        ]/>
        <CasesClasses choix=choix prefixe="grg"/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(voir)>"Voir les groupes proposés"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || apercu.get().map(|g| {
            let nouveaux = g.groupes.iter().filter(|x| x.existant.is_none()).count();
            view! {
                <ul>
                    {g.groupes.into_iter().map(|x| view! {
                        <li>{format!("{} : {}{}", x.code, x.libelle, if x.existant.is_some() { " (existe déjà)" } else { "" })}</li>
                    }).collect_view()}
                </ul>
                {(nouveaux > 0).then(|| view! {
                    <Bouton on_click=Callback::new(confirmer)>{format!("Créer les {nouveaux} groupe(s)")}</Bouton>
                })}
            }
        })}
    }
}

#[component]
fn DemiGroupes(classes: Vec<(Uuid, String)>, ecriture: Ecriture) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let mode = RwSignal::new("alphabetique".to_string());
    let mut o = vec![(String::new(), "Choisir une classe…".to_string())];
    o.extend(classes.into_iter().map(|(i, c)| (i.to_string(), c)));
    let creer = move |_| {
        let Ok(c) = classe.get_untracked().parse::<Uuid>() else {
            ecriture
                .erreur
                .set(Some("Choisissez la classe.".to_string()));
            return;
        };
        let m = mode.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().creer_demi_groupes(c, &m).await?;
            Ok(format!(
                "Demi-groupes créés : {} et {} élèves.",
                r.eleves_a.len(),
                r.eleves_b.len()
            ))
        });
    };
    view! {
        <h3>"Deux demi-groupes d'une classe"</h3>
        <Selection id="grd-classe" libelle="Classe" valeur=classe options=o/>
        <Selection id="grd-mode" libelle="Répartition" valeur=mode options=vec![
            ("alphabetique".to_string(), "Par ordre alphabétique (moitiés)".to_string()),
            ("alterne".to_string(), "Un élève sur deux".to_string()),
            ("equilibre".to_string(), "Équilibré filles et garçons".to_string()),
        ]/>
        <Bouton on_click=Callback::new(creer) en_cours=ecriture.en_cours>"Créer les demi-groupes"</Bouton>
    }
}

#[component]
fn Ajustements(annee: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let groupes = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        ecriture.en_cours.get();
        async move {
            session::client()
                .groupes_structure(id, "", false)
                .await
                .unwrap_or_default()
        }
    });
    let groupe = RwSignal::new(String::new());
    let repartition = RwSignal::new("alphabetique".to_string());
    let dedoublement = RwSignal::new(None::<Dedoublement>);
    let propositions = RwSignal::new(None::<PropositionsGroupe>);
    let erreur = RwSignal::new(None::<String>);
    let id = move || groupe.get_untracked().parse::<Uuid>().ok();
    Effect::new(move |_| {
        groupe.track();
        dedoublement.set(None);
        propositions.set(None);
        erreur.set(None);
    });
    let voir_dedoublement = move |_| {
        let Some(g) = id() else {
            erreur.set(Some("Choisissez le groupe.".to_string()));
            return;
        };
        let r = repartition.get_untracked();
        spawn_local(async move {
            match session::client().dedoubler_groupe(g, &r, true).await {
                Ok(d) => dedoublement.set(Some(d)),
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    let voir_propositions = move |_| {
        let Some(g) = id() else {
            erreur.set(Some("Choisissez le groupe.".to_string()));
            return;
        };
        spawn_local(async move {
            match session::client().propositions_groupe(g).await {
                Ok(p) => propositions.set(Some(p)),
                Err(e) => erreur.set(Some(e.to_string())),
            }
        });
    };
    let dedoubler = move |_| {
        let Some(g) = id() else {
            return;
        };
        let r = repartition.get_untracked();
        dedoublement.set(None);
        ecriture.lancer(async move {
            let d = session::client().dedoubler_groupe(g, &r, false).await?;
            Ok(format!(
                "Groupe dédoublé : {} et {} élèves.",
                d.reste_dans_a.len(),
                d.passent_dans_b.len()
            ))
        });
    };
    view! {
        <h3>"Dédoubler ou mettre à jour un groupe"</h3>
        {move || groupes.get().map(|l: Vec<GroupeDto>| {
            let mut o = vec![(String::new(), "Choisir un groupe…".to_string())];
            o.extend(l.into_iter().map(|g| (g.id.to_string(), format!("{} : {}", g.code, g.libelle))));
            view! { <Selection id="gra-groupe" libelle="Groupe" valeur=groupe options=o/> }
        })}
        <Selection id="gra-repartition" libelle="Répartition du dédoublement" valeur=repartition options=vec![
            ("alphabetique".to_string(), "Par ordre alphabétique".to_string()),
            ("alterne".to_string(), "Un élève sur deux".to_string()),
        ]/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(voir_dedoublement)>"Voir le dédoublement"</Bouton>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(voir_propositions)>"Voir les mises à jour proposées"</Bouton>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || dedoublement.get().filter(|d| !d.applique).map(|d| view! {
            <p>{format!(
                "{} élèves restent dans le groupe, {} passent dans le nouveau, {} cours seront dupliqués (professeur à désigner).",
                d.reste_dans_a.len(), d.passent_dans_b.len(), d.cours_dupliques.len(),
            )}</p>
            <Bouton on_click=Callback::new(dedoubler)>"Dédoubler"</Bouton>
        })}
        {move || propositions.get().map(|p| {
            if !p.regle_complete {
                return view! { <p>"Ce groupe n'a ni enseignement ni classe d'origine : rien ne peut être proposé."</p> }.into_any();
            }
            let (entrants, sortants) = (p.entrants.clone(), p.sortants.clone());
            let rien = entrants.is_empty() && sortants.is_empty();
            view! {
                <p>{format!(
                    "{} élève(s) à ajouter, {} à retirer, {} hors des classes d'origine.",
                    p.entrants.len(), p.sortants.len(), p.hors_classes_origine.len(),
                )}</p>
                {(!rien).then(|| view! {
                    <Bouton on_click=Callback::new(move |_| {
                        let Some(g) = id() else { return };
                        let (e, s) = (entrants.clone(), sortants.clone());
                        propositions.set(None);
                        ecriture.lancer(async move {
                            session::client().appliquer_regle_groupe(g, &e, &s).await?;
                            Ok("Composition mise à jour.".to_string())
                        });
                    })>"Appliquer"</Bouton>
                })}
            }.into_any()
        })}
    }
}
