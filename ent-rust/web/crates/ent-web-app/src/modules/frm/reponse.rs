//! Réponse aux formulaires du moteur (socle 18, lot FO2) : liste « à traiter » et saisie. Le répondant est **calculé** par le
//! serveur (titulaire communicant, ou compte de l'élève selon l'unité) ; l'écran n'envoie jamais qui répond. Les conditions
//! d'affichage sont appliquées ici pour masquer une question et par le serveur pour la refuser. Les questions « accord » ne
//! sont pas encore prises en charge dans cet écran.

use std::collections::{HashMap, HashSet};

use ent_types::frm::{ARepondreFrm, FrmQuestionDto, FrmStructureDto, ReponseFrmBody};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    date_affichee, libelle_type_question, questions_visibles, type_numerique, valeur_depuis_saisie,
    SaisieReponse,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

type Etat = RwSignal<HashMap<Uuid, SaisieReponse>>;

#[component]
pub fn PageFrmARepondre() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().frm_a_repondre().await });
    let droits = crate::noyau::coquille::use_droits();
    view! {
        <Title text="Formulaires à traiter"/>
        <EnTetePage
            surtitre="Communication".to_string()
            titre="Formulaires à traiter".to_string()
            sous_titre="Vous pouvez modifier une réponse tant que le formulaire est ouvert.".to_string()
        >
            {move || droits.get().portail_famille.then(|| view! {
                <LienBouton href=format!("{}/renouvellement", navigation::FORMULAIRES_FRM) variante=Variante::Secondaire>
                    "Renouvellement de rentrée"
                </LienBouton>
            })}
        </EnTetePage>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des formulaires…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }
            .into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Rien à traiter" message="Aucun formulaire ne vous attend pour le moment."/>
            }
            .into_any(),
            Some(Ok(l)) => view! { <ListeARepondre l=l/> }.into_any(),
        }}
    }
}

#[component]
fn ListeARepondre(l: Vec<ARepondreFrm>) -> impl IntoView {
    // Aucun nom d'élève dans ce contrat : les enfants se distinguent par leur rang d'apparition.
    let mut rang: Vec<Uuid> = Vec::new();
    for a in &l {
        if !rang.contains(&a.eleve_id) {
            rang.push(a.eleve_id);
        }
    }
    let plusieurs = rang.len() > 1;
    view! {
        <ul class="jvs-liste">
            {l.into_iter().map(|a| {
                let n = rang.iter().position(|e| *e == a.eleve_id).map(|i| i + 1).unwrap_or(1);
                let href = if a.anonyme {
                    format!("{}/{}/anonyme", navigation::FORMULAIRES_FRM, a.formulaire_id)
                } else {
                    format!("{}/{}/eleves/{}", navigation::FORMULAIRES_FRM, a.formulaire_id, a.eleve_id)
                };
                let enfant = (plusieurs && !a.anonyme).then(|| format!(" · enfant {n}"));
                view! {
                    <li class="jvs-ligne">
                        <div>
                            <a href=href><strong>{a.titre.clone()}</strong></a>
                            <span class="texte-attenue">{enfant.unwrap_or_default()}</span>
                            <p class="texte-attenue">{format!("Échéance : {}", date_affichee(a.echeance))}</p>
                        </div>
                        <Badge
                            libelle=if a.deja_repondu { "Répondu" } else { "À traiter" }
                            ton=if a.deja_repondu { TonEtat::Ok } else { TonEtat::Avertissement }
                        />
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
pub fn PageFrmRepondre() -> impl IntoView {
    let params = use_params_map();
    let ids = Memo::new(move |_| {
        params.with(|p| {
            let f = p.get("id").and_then(|i| i.parse::<Uuid>().ok());
            let e = p.get("eleve").and_then(|i| i.parse::<Uuid>().ok());
            f.zip(e)
        })
    });
    let structure = LocalResource::new(move || {
        let ids = ids.get();
        async move {
            match ids {
                Some((f, e)) => session::client().frm_pour_repondre(f, e).await,
                None => Err(ApiError::Introuvable("formulaire invalide".into())),
            }
        }
    });
    view! {
        <Title text="Répondre à un formulaire"/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::ACCUEIL>"Aujourd'hui"</a>
            <span aria-hidden="true">" › "</span>
            <a href=format!("{}/a-repondre", navigation::FORMULAIRES_FRM)>"Formulaires à traiter"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Répondre"</span>
        </nav>
        {move || match (structure.get(), ids.get()) {
            (None, _) => view! { <Squelette lignes=4 libelle="Chargement du formulaire…"/> }.into_any(),
            (Some(Err(e)), _) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| structure.refetch())/>
            }
            .into_any(),
            (Some(Ok(s)), Some((f, e))) => view! { <Saisie s=s formulaire=f eleve=e/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Saisie(s: FrmStructureDto, formulaire: Uuid, eleve: Uuid) -> impl IntoView {
    let etat: Etat = RwSignal::new(HashMap::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| ()));
    let erreur = RwSignal::new(None::<String>);
    let recu = RwSignal::new(None::<String>);
    let s = StoredValue::new(s);
    let a_accord = s.with_value(|s| {
        s.sections
            .iter()
            .flat_map(|x| &x.questions)
            .any(|q| q.type_question == "accord")
    });
    let visibles = Memo::new(move |_| {
        let choix: HashMap<Uuid, HashSet<Uuid>> = etat.with(|m| {
            m.iter()
                .map(|(k, v)| (*k, v.options.iter().copied().collect()))
                .collect()
        });
        s.with_value(|s| questions_visibles(s, &choix))
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {a_accord.then(|| view! {
            <Alerte niveau=Niveau::Avertissement
                titre="Ce formulaire contient une question d'accord (autorisation, droit à l'image…). Elle ne peut pas encore être traitée dans cet écran.".to_string()/>
        })}
        <form on:submit=move |ev| {
            ev.prevent_default();
            let vis = visibles.get_untracked();
            let saisies = etat.get_untracked();
            let mut valeurs = Vec::new();
            let resultat: Result<(), String> = s.with_value(|s| {
                for q in s.sections.iter().flat_map(|x| &x.questions) {
                    if !vis.contains(&q.id) {
                        continue;
                    }
                    let r = saisies.get(&q.id).cloned().unwrap_or_default();
                    if let Some(v) = valeur_depuis_saisie(q, &r)? {
                        valeurs.push(v);
                    }
                }
                Ok(())
            });
            match resultat {
                Err(m) => erreur.set(Some(m)),
                Ok(()) => {
                    erreur.set(None);
                    let body = ReponseFrmBody { eleve_id: eleve, valeurs, accords: Vec::new() };
                    ecriture.lancer(async move {
                        let r = session::client().frm_repondre(formulaire, &body).await?;
                        recu.set(Some(if r.remplace_une_reponse {
                            "Votre réponse précédente a été remplacée.".to_string()
                        } else {
                            "Votre réponse est enregistrée.".to_string()
                        }));
                        Ok(format!("Réponse enregistrée (version {}).", r.version_numero))
                    });
                }
            }
        }>
            {s.with_value(|s| s.sections.clone()).into_iter().map(|sec| view! {
                <fieldset class="frm-section">
                    <legend>{sec.titre.clone()}</legend>
                    {sec.aide.clone().map(|a| view! { <p class="texte-attenue">{a}</p> })}
                    {sec.questions.into_iter().map(|q| {
                        let qid = q.id;
                        view! {
                            <Show when=move || visibles.with(|v| v.contains(&qid))>
                                <Champ q=q.clone() etat=etat/>
                            </Show>
                        }
                    }).collect_view()}
                </fieldset>
            }).collect_view()}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {move || recu.get().map(|m| view! { <p role="status">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Envoyer ma réponse"</Bouton>
        </form>
    }
}

fn maj(etat: Etat, q: Uuid, f: impl FnOnce(&mut SaisieReponse)) {
    etat.update(|m| f(m.entry(q).or_default()));
}

#[component]
pub(super) fn Champ(q: FrmQuestionDto, etat: Etat) -> impl IntoView {
    let qid = q.id;
    let t = q.type_question.clone();
    let libelle = if q.obligatoire {
        q.libelle.clone()
    } else {
        format!("{} (facultatif)", q.libelle)
    };
    let id = format!("frm-rep-{qid}");
    let aide = q.aide.clone();
    match t.as_str() {
        "information" => view! {
            <div class="frm-info"><p><strong>{q.libelle.clone()}</strong></p>{aide.map(|a| view! { <p class="texte-attenue">{a}</p> })}</div>
        }
        .into_any(),
        "accord" => view! {
            <p class="texte-attenue">{format!("{} : question d'accord, non traitée dans cet écran.", q.libelle)}</p>
        }
        .into_any(),
        "texte_long" => {
            let v = RwSignal::new(String::new());
            Effect::new(move |_| {
                let x = v.get();
                maj(etat, qid, |s| s.texte = x);
            });
            view! { <ZoneTexte id=id libelle=libelle valeur=v aide=aide.unwrap_or_default()/> }.into_any()
        }
        "texte_court" | "nombre" | "echelle" | "date" | "heure" => {
            let v = RwSignal::new(String::new());
            Effect::new(move |_| {
                let x = v.get();
                maj(etat, qid, |s| s.texte = x);
            });
            let genre = match t.as_str() {
                "date" => "date",
                "heure" => "time",
                _ => "text",
            };
            let aide = if type_numerique(&t) {
                let bornes = match (q.min_nombre, q.max_nombre) {
                    (Some(a), Some(b)) => Some(format!("Entre {a} et {b}.")),
                    (Some(a), None) => Some(format!("Au moins {a}.")),
                    (None, Some(b)) => Some(format!("Au plus {b}.")),
                    _ => None,
                };
                bornes.or(aide)
            } else {
                aide
            };
            view! {
                <ChampTexte id=id libelle=libelle valeur=v genre=genre aide=aide.unwrap_or_default()
                    inputmode=if type_numerique(&t) { "decimal" } else { "" }/>
            }
            .into_any()
        }
        "choix_unique" | "liste" | "oui_non" => {
            let v = RwSignal::new(String::new());
            Effect::new(move |_| {
                let x = v.get();
                let o = Uuid::parse_str(&x).ok();
                maj(etat, qid, |s| s.options = o.into_iter().collect());
            });
            let mut options = vec![(String::new(), "— Choisir —".to_string())];
            options.extend(q.options.iter().map(|o| (o.id.to_string(), o.libelle.clone())));
            view! { <Selection id=id libelle=libelle valeur=v options=options aide=aide.unwrap_or_default()/> }.into_any()
        }
        "choix_multiple" => {
            let cases: Vec<(Uuid, String, RwSignal<bool>)> = q
                .options
                .iter()
                .map(|o| (o.id, o.libelle.clone(), RwSignal::new(false)))
                .collect();
            let suivi = cases.clone();
            Effect::new(move |_| {
                let choisies: Vec<Uuid> = suivi
                    .iter()
                    .filter(|(_, _, c)| c.get())
                    .map(|(i, _, _)| *i)
                    .collect();
                maj(etat, qid, |s| s.options = choisies);
            });
            view! {
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{libelle}</legend>
                    {cases.into_iter().map(|(oid, l, c)| view! {
                        <Case id=format!("{id}-{oid}") libelle=l coche=c/>
                    }).collect_view()}
                </fieldset>
            }
            .into_any()
        }
        "grille" => {
            let options: Vec<(String, String)> = std::iter::once((String::new(), "— Choisir —".to_string()))
                .chain(q.options.iter().map(|o| (o.id.to_string(), o.libelle.clone())))
                .collect();
            let lignes: Vec<(Uuid, String, RwSignal<String>)> = q
                .lignes
                .iter()
                .map(|l| (l.id, l.libelle.clone(), RwSignal::new(String::new())))
                .collect();
            let suivi = lignes.clone();
            Effect::new(move |_| {
                let g: Vec<(Uuid, Uuid)> = suivi
                    .iter()
                    .filter_map(|(l, _, v)| Uuid::parse_str(&v.get()).ok().map(|o| (*l, o)))
                    .collect();
                maj(etat, qid, |s| s.grille = g);
            });
            view! {
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{libelle}</legend>
                    {lignes.into_iter().map(|(lid, l, v)| view! {
                        <Selection id=format!("{id}-{lid}") libelle=l valeur=v options=options.clone()/>
                    }).collect_view()}
                </fieldset>
            }
            .into_any()
        }
        "classement" => {
            let options: Vec<(String, String)> = std::iter::once((String::new(), "— Choisir —".to_string()))
                .chain(q.options.iter().map(|o| (o.id.to_string(), o.libelle.clone())))
                .collect();
            let rangs: Vec<RwSignal<String>> = q.options.iter().map(|_| RwSignal::new(String::new())).collect();
            let suivi = rangs.clone();
            Effect::new(move |_| {
                let c: Vec<Uuid> = suivi
                    .iter()
                    .filter_map(|v| Uuid::parse_str(&v.get()).ok())
                    .collect();
                // Un classement incomplet reste vide : le serveur exige toutes les options, chacune une fois.
                let complet = c.len() == suivi.len();
                maj(etat, qid, |s| s.classement = if complet { c } else { Vec::new() });
            });
            view! {
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{libelle}</legend>
                    <p class="texte-attenue">"Classez toutes les options, de la première à la dernière, chacune une seule fois."</p>
                    {rangs.into_iter().enumerate().map(|(i, v)| view! {
                        <Selection id=format!("{id}-{i}") libelle=format!("Rang {}", i + 1) valeur=v options=options.clone()/>
                    }).collect_view()}
                </fieldset>
            }
            .into_any()
        }
        "prise_connaissance" => {
            let c = RwSignal::new(false);
            Effect::new(move |_| {
                let x = c.get();
                maj(etat, qid, |s| s.confirme = x);
            });
            view! {
                <div>
                    {aide.map(|a| view! { <p class="texte-attenue">{a}</p> })}
                    <Case id=id libelle=format!("J'ai pris connaissance : {}", q.libelle) coche=c/>
                </div>
            }
            .into_any()
        }
        autre => view! {
            <p class="texte-attenue">{format!("{} : type « {} » non pris en charge.", q.libelle, libelle_type_question(autre))}</p>
        }
        .into_any(),
    }
}
