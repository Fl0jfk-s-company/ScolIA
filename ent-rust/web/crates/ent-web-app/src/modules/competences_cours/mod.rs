//! **Saisie par cours** (`/web/competences/saisie`, socle 22) : observation rapide (un élément, un geste par élève, CMP-120)
//! et synthèses de la période pour toute la classe (CMP-141). Le serveur reste juge du droit, de l'échelle et de la période.

use std::collections::HashMap;

use ent_types::competences::EchelleDto;
use ent_types::competences_suivi::{
    CoursCompetencesDto, EleveCoursDto, LigneSyntheseCoursDto, PositionnerDto,
    SyntheseLigneSaisieDto, SynthesesLotDto,
};
use ent_web_ui::{Bouton, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::competences_suivi::modele::{
    echelle_synthese, elements_positionnables, libelle_niveau, options_elements, options_niveaux,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE: &str = "/web/competences/saisie";

fn options_cours(c: &[CoursCompetencesDto]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "Choisir un cours".to_string())];
    o.extend(c.iter().map(|x| {
        (
            x.id.to_string(),
            format!("{} — {}", x.cible_code, x.libelle),
        )
    }));
    o
}

#[component]
pub fn PageSaisieCours() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let cours = client.cmpcl_cours().await?;
        let national = client.cmp_national().await?;
        Ok::<_, ent_web_api::ApiError>((cours, national.echelles))
    });
    view! {
        <Title text="Saisie des compétences"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Saisie par cours".to_string()
            sous_titre="Observer toute la classe sur un élément, ou valider les synthèses de la période.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((c, _))) if c.is_empty() => view! { <EtatVide titre="Aucun cours" message="Aucun cours ne vous est attribué aujourd'hui."/> }.into_any(),
            Some(Ok((c, echelles))) => view! { <Saisie cours=c echelles=StoredValue::new(echelles)/> }.into_any(),
        }}
    }
}

#[component]
fn Saisie(
    cours: Vec<CoursCompetencesDto>,
    echelles: StoredValue<Vec<EchelleDto>>,
) -> impl IntoView {
    let choisi = RwSignal::new(String::new());
    let mode = RwSignal::new("observation".to_string());
    let options = options_cours(&cours);
    view! {
        <Selection id="cmp-cours".to_string() libelle="Cours".to_string() valeur=choisi options=options/>
        <Selection id="cmp-mode".to_string() libelle="Saisir".to_string() valeur=mode options=vec![
            ("observation".to_string(), "Une observation rapide".to_string()),
            ("syntheses".to_string(), "Les synthèses de la période".to_string()),
        ]/>
        {move || Uuid::parse_str(&choisi.get()).ok().map(|id| {
            if mode.get() == "syntheses" {
                view! { <Syntheses cours=id echelles=echelles/> }.into_any()
            } else {
                view! { <Observation cours=id echelles=echelles/> }.into_any()
            }
        })}
    }
}

// ---------- Observation rapide ----------

#[component]
fn Observation(cours: Uuid, echelles: StoredValue<Vec<EchelleDto>>) -> impl IntoView {
    let referentiel = RwSignal::new(String::new());
    let element = RwSignal::new(String::new());
    let echelle = RwSignal::new("maitrise".to_string());
    let eleves =
        LocalResource::new(move || async move { session::client().cmpcl_eleves(cours).await });
    let referentiels = LocalResource::new(|| async { session::client().cmp_referentiels().await });
    let elements = LocalResource::new(move || {
        let version = Uuid::parse_str(&referentiel.get()).ok();
        async move {
            match version {
                Some(v) => session::client().cmp_version(v).await.map(Some),
                None => Ok(None),
            }
        }
    });
    // Échelle propre de l'élément (CECRL, LSL…) : elle l'emporte sur le choix.
    let imposee = LocalResource::new(move || {
        let id = Uuid::parse_str(&element.get()).ok();
        async move {
            match id {
                Some(e) => session::client()
                    .cmp_element_echelle(e)
                    .await
                    .ok()
                    .and_then(|x| x.echelle),
                None => None,
            }
        }
    });
    Effect::new(move |_| {
        referentiel.track();
        element.set(String::new());
    });
    view! {
        {move || match referentiels.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des référentiels…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiels.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut o = vec![(String::new(), "Choisir un référentiel".to_string())];
                o.extend(l.iter().filter_map(|r| {
                    r.versions.iter().find(|v| v.etat == "publiee").map(|v| (v.id.to_string(), format!("{} — {}", r.code, r.libelle)))
                }));
                view! { <Selection id="cmp-ref".to_string() libelle="Référentiel".to_string() valeur=referentiel options=o/> }.into_any()
            }
        }}
        {move || match elements.get() {
            Some(Ok(Some(v))) => {
                let mut o = vec![(String::new(), "Choisir un élément".to_string())];
                o.extend(options_elements(&elements_positionnables(&v)));
                view! { <Selection id="cmp-element".to_string() libelle="Élément observé".to_string() valeur=element options=o/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| elements.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        {move || {
            let id = Uuid::parse_str(&element.get()).ok()?;
            let propre = imposee.get()?;
            let choix = echelles.with_value(|e| e.iter().map(|x| (x.code.clone(), x.libelle.clone())).collect::<Vec<_>>());
            let selection = propre.is_none().then(|| view! {
                <Selection id="cmp-echelle".to_string() libelle="Échelle de l'année".to_string() valeur=echelle options=choix/>
            });
            let liste = match eleves.get()? {
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                Ok(l) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Aucun élève de ce cours à évaluer."/> }.into_any(),
                Ok(l) => {
                    let code = propre.unwrap_or_else(|| echelle.get());
                    let niveaux = echelles.with_value(|e| e.iter().find(|x| x.code == code).map(options_niveaux).unwrap_or_default());
                    view! { <ListeObservation eleves=l element=id niveaux=niveaux/> }.into_any()
                }
            };
            Some(view! { {selection} {liste} })
        }}
    }
}

#[component]
fn ListeObservation(
    eleves: Vec<EleveCoursDto>,
    element: Uuid,
    niveaux: Vec<(String, String)>,
) -> impl IntoView {
    let niveaux = StoredValue::new(niveaux);
    view! {
        <p class="texte-attenue">"Un geste enregistre aussitôt ; un second le corrige."</p>
        <ul>
            {eleves.into_iter().map(|e| view! { <li><LigneObservation eleve=e element=element niveaux=niveaux/></li> }).collect_view()}
        </ul>
    }
}

#[component]
fn LigneObservation(
    eleve: EleveCoursDto,
    element: Uuid,
    niveaux: StoredValue<Vec<(String, String)>>,
) -> impl IntoView {
    let fait = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let id = eleve.eleve_id;
    view! {
        <p><strong>{format!("{} {}", eleve.nom, eleve.prenom)}</strong></p>
        <div role="group">
            {niveaux.get_value().into_iter().filter(|(c, _)| !c.is_empty()).map(|(code, libelle)| {
                let (c1, c2) = (code.clone(), code.clone());
                view! {
                    <button
                        type="button"
                        class="ui-btn ui-btn--secondaire"
                        aria-pressed=move || (fait.get().as_deref() == Some(c1.as_str())).to_string()
                        disabled=move || ecriture.en_cours.get()
                        on:click=move |_| {
                            let code = c2.clone();
                            let p = PositionnerDto {
                                eleve_id: id,
                                element_id: element,
                                date: None,
                                statut: "positionne".to_string(),
                                niveau: Some(code.clone()),
                                motif: None,
                            };
                            ecriture.lancer(async move {
                                session::client().cmpsv_positionner(&p).await?;
                                fait.set(Some(code));
                                Ok("Enregistré.".to_string())
                            });
                        }
                    >{libelle}</button>
                }
            }).collect_view()}
        </div>
        <RetourEcriture ecriture=ecriture/>
    }
}

// ---------- Synthèses de la période ----------

#[component]
fn Syntheses(cours: Uuid, echelles: StoredValue<Vec<EchelleDto>>) -> impl IntoView {
    let periode = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let periodes =
        LocalResource::new(move || async move { session::client().eva3_periodes(cours).await });
    let lignes = LocalResource::new(move || {
        version.track();
        let p = Uuid::parse_str(&periode.get()).ok();
        async move {
            match p {
                Some(p) => session::client().cmpcl_syntheses(cours, p).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        {move || match periodes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut o = vec![(String::new(), "Choisir une période".to_string())];
                o.extend(l.iter().map(|p| (p.id.to_string(), p.libelle.clone())));
                view! { <Selection id="cmp-periode".to_string() libelle="Période".to_string() valeur=periode options=o/> }.into_any()
            }
        }}
        <RetourEcriture ecriture=ecriture/>
        {move || match lignes.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            Some(Ok(Some(l))) => match Uuid::parse_str(&periode.get_untracked()) {
                Ok(p) => view! { <TableauSynthesesCours lignes=l cours=cours periode=p echelles=echelles ecriture=ecriture/> }.into_any(),
                Err(_) => ().into_any(),
            },
            _ => ().into_any(),
        }}
    }
}

#[component]
fn TableauSynthesesCours(
    lignes: Vec<LigneSyntheseCoursDto>,
    cours: Uuid,
    periode: Uuid,
    echelles: StoredValue<Vec<EchelleDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let options =
        echelles.with_value(|e| echelle_synthese(e).map(options_niveaux).unwrap_or_default());
    let mut choix = vec![(String::new(), "—".to_string())];
    choix.extend(options.into_iter().filter(|(c, _)| !c.is_empty()));
    choix.push(("non_evalue".to_string(), "Non évalué".to_string()));
    // Valeur de départ : ce qui est enregistré, jamais la proposition (le professeur la reprend par un geste).
    let saisies: Vec<(Uuid, String, Option<String>, RwSignal<String>)> = lignes
        .iter()
        .map(|l| {
            let depart = match l.statut.as_deref() {
                Some("valide") => l.niveau_code.clone().unwrap_or_default(),
                Some(s) => s.to_string(),
                None => String::new(),
            };
            (
                l.eleve_id,
                depart,
                l.propose.clone(),
                RwSignal::new(String::new()),
            )
        })
        .collect();
    for (_, depart, _, valeur) in &saisies {
        valeur.set(depart.clone());
    }
    let noms: HashMap<Uuid, String> = lignes
        .iter()
        .map(|l| (l.eleve_id, format!("{} {}", l.nom, l.prenom)))
        .collect();
    let saisies = StoredValue::new(saisies);
    let noms = StoredValue::new(noms);
    let reprendre = move |_| {
        saisies.with_value(|s| {
            for (_, _, propose, valeur) in s {
                if let (true, Some(p)) = (valeur.get_untracked().is_empty(), propose) {
                    valeur.set(p.clone());
                }
            }
        });
    };
    let enregistrer = move |_| {
        // Seules les lignes modifiées partent.
        let envoi: Vec<SyntheseLigneSaisieDto> = saisies.with_value(|s| {
            s.iter()
                .filter_map(|(eleve, depart, _, valeur)| {
                    let v = valeur.get_untracked();
                    if v.is_empty() || v == *depart {
                        return None;
                    }
                    let (statut, niveau) = if v.starts_with("non_evalue") {
                        (v, None)
                    } else {
                        ("valide".to_string(), Some(v))
                    };
                    Some(SyntheseLigneSaisieDto {
                        eleve_id: *eleve,
                        statut,
                        niveau,
                    })
                })
                .collect()
        });
        if envoi.is_empty() {
            return;
        }
        let lot = SynthesesLotDto {
            periode_id: periode,
            lignes: envoi,
        };
        ecriture.lancer(async move {
            let bilan = session::client()
                .cmpcl_enregistrer_syntheses(cours, &lot)
                .await?;
            let mut message = format!("{} synthèse(s) enregistrée(s).", bilan.enregistrees);
            for r in bilan.refus {
                let nom = noms
                    .with_value(|n| n.get(&r.eleve_id).cloned())
                    .unwrap_or_default();
                message.push_str(&format!(" Non enregistrée pour {nom} : {}.", r.motif));
            }
            Ok(message)
        });
    };
    view! {
        <ul>
            {lignes.into_iter().enumerate().map(|(i, l)| {
                let valeur = saisies.with_value(|s| s[i].3);
                let proposition = l.propose.as_deref()
                    .map(|p| format!("Proposé : {}. ", echelles.with_value(|e| libelle_niveau(e, p))))
                    .unwrap_or_default();
                view! {
                    <li>
                        <Selection
                            id=format!("cmp-syn-{}", l.eleve_id)
                            libelle=format!("{} {}", l.nom, l.prenom)
                            valeur=valeur
                            options=choix.clone()
                            aide=format!("{proposition}{}", l.explication)
                        />
                    </li>
                }
            }).collect_view()}
        </ul>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(reprendre)>"Reprendre les propositions dans les lignes vides"</Bouton>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les synthèses"</Bouton>
    }
}
