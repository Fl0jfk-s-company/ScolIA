//! Conseils de classe (socle 23, lots B1 à B4) : planification, préparation, séance, procès-verbal et synthèse pour les
//! délégués. Le serveur décide des droits et des états ; l'écran ne montre que les gestes permis par la fiche reçue.

mod fiche;
pub mod modele;

pub use fiche::PageConseilClasse;

use ent_types::conseils::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{libelle_etat, RACINE};

pub fn options(choix: &[ChoixDto], vide: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), vide.to_string()))
        .chain(choix.iter().map(|c| (c.id.to_string(), c.libelle.clone())))
        .collect()
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "tenu" | "clos" => TonEtat::Ok,
        "en_seance" | "prepare" => TonEtat::Info,
        "annule" => TonEtat::Neutre,
        _ => TonEtat::Avertissement,
    }
}

#[component]
pub fn PageConseilsClasse() -> impl IntoView {
    let accueil = LocalResource::new(|| async { session::client().conseils_accueil().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| accueil.refetch()));
    view! {
        <Title text="Conseils de classe"/>
        <EnTetePage
            surtitre="Pédagogie".to_string()
            titre="Conseils de classe".to_string()
            sous_titre="Planifier, préparer, tenir la séance et rédiger le procès-verbal.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match accueil.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des conseils…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accueil.refetch())/> }.into_any(),
            Some(Ok(a)) => view! { <Accueil accueil=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Accueil(accueil: AccueilConseilsDto, ecriture: Ecriture) -> impl IntoView {
    let liste = accueil.conseils.clone();
    let planifier = accueil.peut_planifier.then(|| {
        view! {
            <Planification accueil=accueil.clone() ecriture=ecriture/>
            <Serie accueil=accueil.clone() ecriture=ecriture/>
            {(!accueil.series_passees.is_empty()).then(|| view! { <CopieSerie accueil=accueil.clone() ecriture=ecriture/> })}
        }
    });
    let mentions = accueil.peut_parametrer.then(|| {
        view! {
            <Mentions mentions=accueil.mentions.clone() ecriture=ecriture/>
            <Signaux ecriture=ecriture/>
        }
    });
    view! {
        {planifier}
        {if liste.is_empty() {
            view! { <EtatVide titre="Aucun conseil" message="Aucun conseil de classe ne vous concerne pour le moment."/> }.into_any()
        } else {
            view! {
                <ul class="jvs-liste">
                    {liste.into_iter().map(|c| view! {
                        <li class="jvs-ligne">
                            <a href=format!("{RACINE}/{}", c.id)>{format!("{} · {}", c.classe, c.periode)}</a>
                            <span>{c.debut_local.clone()}</span>
                            <span class="texte-attenue">{c.salle.clone().unwrap_or_default()}</span>
                            <span class="texte-attenue">{format!("Présidence : {}", c.president)}</span>
                            <Badge libelle=libelle_etat(&c.etat) ton=ton_etat(&c.etat)/>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {mentions}
    }
}

#[component]
fn Planification(accueil: AccueilConseilsDto, ecriture: Ecriture) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("17:00".to_string());
    let salle = RwSignal::new(String::new());
    let president = RwSignal::new(String::new());
    let secretaire = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let id = |s: RwSignal<String>| Uuid::parse_str(&s.get_untracked()).ok();
        let (Some(classe_id), Some(periode_id), Some(president_user_id)) =
            (id(classe), id(periode), id(president))
        else {
            ecriture.erreur.set(Some(
                "Choisissez la classe, la période et le président.".into(),
            ));
            return;
        };
        let (Ok(jour), Ok(heure)) = (
            jour.get_untracked().parse(),
            chrono::NaiveTime::parse_from_str(&heure.get_untracked(), "%H:%M"),
        ) else {
            ecriture
                .erreur
                .set(Some("Saisissez la date et l'heure.".into()));
            return;
        };
        let body = PlanifierBody {
            classe_id,
            periode_id,
            jour,
            heure,
            salle_id: id(salle),
            president_user_id,
            secretaire_user_id: id(secretaire),
        };
        ecriture.lancer(async move {
            session::client().conseil_planifier(&body).await?;
            Ok("Conseil planifié ; les professeurs de la classe sont convoqués.".into())
        });
    });
    view! {
        <details class="eva-details">
            <summary>"Planifier un conseil"</summary>
            <div class="eva-formulaire">
                <Selection id="cc-classe" libelle="Classe" valeur=classe options=options(&accueil.classes, "Choisir…")/>
                <Selection id="cc-periode" libelle="Période" valeur=periode options=options(&accueil.periodes, "Choisir…")/>
                <ChampTexte id="cc-jour" libelle="Date" genre="date" valeur=jour/>
                <ChampTexte id="cc-heure" libelle="Heure" genre="time" valeur=heure/>
                <Selection id="cc-salle" libelle="Salle" valeur=salle options=options(&accueil.salles, "Aucune")/>
                <Selection id="cc-president" libelle="Président" valeur=president options=options(&accueil.personnel, "Choisir…")/>
                <Selection id="cc-secretaire" libelle="Secrétaire de séance" valeur=secretaire options=options(&accueil.personnel, "Aucun")/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Planifier"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Serie(accueil: AccueilConseilsDto, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let president = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("16:00".to_string());
    let intervalle = RwSignal::new("75".to_string());
    let salle = RwSignal::new(String::new());
    let classes: Vec<(Uuid, String, RwSignal<bool>)> = accueil
        .classes
        .iter()
        .map(|c| (c.id, c.libelle.clone(), RwSignal::new(false)))
        .collect();
    let choix = StoredValue::new(classes.clone());
    let envoyer = Callback::new(move |_| {
        let id = |s: RwSignal<String>| Uuid::parse_str(&s.get_untracked()).ok();
        let retenues: Vec<Uuid> = choix.with_value(|c| {
            c.iter()
                .filter(|x| x.2.get_untracked())
                .map(|x| x.0)
                .collect()
        });
        let (
            Some(periode_id),
            Some(president_user_id),
            Ok(jour),
            Ok(heure),
            Ok(intervalle_minutes),
        ) = (
            id(periode),
            id(president),
            jour.get_untracked().parse(),
            chrono::NaiveTime::parse_from_str(&heure.get_untracked(), "%H:%M"),
            intervalle.get_untracked().trim().parse::<u32>(),
        )
        else {
            ecriture.erreur.set(Some(
                "Choisissez la période, le président, la date, l'heure et l'intervalle.".into(),
            ));
            return;
        };
        if retenues.is_empty() || libelle.get_untracked().trim().is_empty() {
            ecriture.erreur.set(Some(
                "Nommez la série et cochez au moins une classe.".into(),
            ));
            return;
        }
        let body = SerieLocaleBody {
            periode_id,
            libelle: libelle.get_untracked().trim().to_string(),
            president_user_id,
            jour,
            heure,
            intervalle_minutes,
            salle_id: id(salle),
            classes: retenues,
        };
        ecriture.lancer(async move {
            let s = session::client().conseil_serie_suite(&body).await?;
            Ok(format!(
                "{} conseils planifiés à la suite.",
                s.conseils.len()
            ))
        });
    });
    view! {
        <details class="eva-details">
            <summary>"Planifier une série à la suite"</summary>
            <div class="eva-formulaire">
                <ChampTexte id="cs-libelle" libelle="Nom de la série" valeur=libelle/>
                <Selection id="cs-periode" libelle="Période" valeur=periode options=options(&accueil.periodes, "Choisir…")/>
                <Selection id="cs-president" libelle="Président" valeur=president options=options(&accueil.personnel, "Choisir…")/>
                <ChampTexte id="cs-jour" libelle="Date" genre="date" valeur=jour/>
                <ChampTexte id="cs-heure" libelle="Heure du premier" genre="time" valeur=heure/>
                <ChampTexte id="cs-intervalle" libelle="Minutes entre deux conseils" genre="number" valeur=intervalle/>
                <Selection id="cs-salle" libelle="Salle" valeur=salle options=options(&accueil.salles, "Aucune")/>
                <fieldset>
                    <legend>"Classes, dans l'ordre affiché"</legend>
                    {classes.into_iter().map(|(id, l, c)| view! { <Case id=format!("cs-c-{id}") libelle=l coche=c/> }).collect_view()}
                </fieldset>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Planifier la série"</Bouton>
            </div>
        </details>
    }
}

/// BUL-114 : mêmes classes, même jour de la semaine et même heure qu'une année passée.
#[component]
fn CopieSerie(accueil: AccueilConseilsDto, ecriture: Ecriture) -> impl IntoView {
    let source = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let president = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let id = |s: RwSignal<String>| Uuid::parse_str(&s.get_untracked()).ok();
        let (Some(source_serie_id), Some(periode_id), Some(president_user_id)) =
            (id(source), id(periode), id(president))
        else {
            ecriture.erreur.set(Some(
                "Choisissez la série à reprendre, la période et le président.".into(),
            ));
            return;
        };
        let libelle = libelle.get_untracked().trim().to_string();
        if libelle.is_empty() {
            ecriture.erreur.set(Some("Nommez la série.".into()));
            return;
        }
        let body = CopieSerieDto {
            source_serie_id,
            periode_id,
            libelle,
            president_user_id,
        };
        ecriture.lancer(async move {
            let r = session::client().conseil_serie_copier(&body).await?;
            let absentes = if r.classes_absentes.is_empty() {
                String::new()
            } else {
                format!(
                    " Sans classe équivalente cette année : {}.",
                    r.classes_absentes.join(", ")
                )
            };
            Ok(format!(
                "{} conseils planifiés. Vérifiez les dates qui tombent en vacances.{absentes}",
                r.planifies
            ))
        });
    });
    view! {
        <details class="eva-details">
            <summary>"Reprendre une série d'une année passée"</summary>
            <div class="eva-formulaire">
                <Selection id="cc-source" libelle="Série à reprendre" valeur=source options=options(&accueil.series_passees, "Choisir…")/>
                <Selection id="cc-periode" libelle="Période" valeur=periode options=options(&accueil.periodes, "Choisir…")/>
                <Selection id="cc-president" libelle="Président" valeur=president options=options(&accueil.personnel, "Choisir…")/>
                <ChampTexte id="cc-libelle" libelle="Nom de la série" valeur=libelle/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=envoyer>"Reprendre la série"</Bouton>
            </div>
        </details>
    }
}

fn nombre(s: RwSignal<String>) -> Option<f64> {
    s.get_untracked().trim().replace(',', ".").parse().ok()
}

/// Les seuils des signaux du dossier, propres à l'établissement.
#[component]
fn Signaux(ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().conseil_alertes().await });
    view! {
        <details class="eva-details">
            <summary>"Signaux du dossier de conseil"</summary>
            {move || match donnees.get() {
                Some(Ok(r)) => view! { <FormulaireSignaux r=r ecriture=ecriture/> }.into_any(),
                Some(Err(e)) => view! { <p class="ui-erreur">{e.to_string()}</p> }.into_any(),
                None => view! { <Squelette libelle="Chargement des seuils"/> }.into_any(),
            }}
        </details>
    }
}

#[component]
fn FormulaireSignaux(
    r: ent_types::conseils::ReglageAlertesDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let moyenne = RwSignal::new(r.moyenne_sous.to_string());
    let baisse = RwSignal::new(r.baisse.to_string());
    let matiere = RwSignal::new(r.matiere_sous.to_string());
    let nb = RwSignal::new(r.nb_matieres.to_string());
    let absences = RwSignal::new(r.absences_nj.to_string());
    let enregistrer = Callback::new(move |_| {
        let (Some(moyenne_sous), Some(b), Some(matiere_sous), Some(n), Some(a)) = (
            nombre(moyenne),
            nombre(baisse),
            nombre(matiere),
            nombre(nb),
            nombre(absences),
        ) else {
            ecriture.erreur.set(Some("Saisissez des nombres.".into()));
            return;
        };
        let r = ent_types::conseils::ReglageAlertesDto {
            moyenne_sous,
            baisse: b,
            matiere_sous,
            nb_matieres: n as i16,
            absences_nj: a as i16,
        };
        ecriture.lancer(async move {
            session::client().conseil_regler_alertes(&r).await?;
            Ok("Seuils enregistrés.".into())
        });
    });
    view! {
        <div class="eva-formulaire">
            <ChampTexte id="cc-sig-moy" libelle="Signaler une moyenne générale sous" valeur=moyenne/>
            <ChampTexte id="cc-sig-baisse" libelle="Signaler une baisse d'au moins (points)" valeur=baisse/>
            <ChampTexte id="cc-sig-mat" libelle="Matière faible sous" valeur=matiere/>
            <ChampTexte id="cc-sig-nb" libelle="Nombre de matières faibles (0 : jamais)" valeur=nb/>
            <ChampTexte id="cc-sig-abs" libelle="Demi-journées non justifiées (0 : jamais)" valeur=absences/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer les seuils"</Bouton>
        </div>
    }
}

#[component]
fn Mentions(mentions: Vec<MentionTypeDto>, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("distinction".to_string());
    let ordre = mentions.len() as i16 + 1;
    let regle_moyenne = RwSignal::new(String::new());
    let regle_sous = RwSignal::new(String::new());
    let regle_absences = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let l = libelle.get_untracked().trim().to_string();
        if l.is_empty() {
            ecriture
                .erreur
                .set(Some("Saisissez le libellé de la mention.".into()));
            return;
        }
        let body = MentionTypeSaisieDto {
            code: modele::code_de(&l),
            libelle: l,
            nature: nature.get_untracked(),
            imprimee: true,
            ordre,
            regle_moyenne_min: nombre(regle_moyenne),
            regle_aucune_sous: nombre(regle_sous),
            regle_absences_nj_max: nombre(regle_absences).map(|x| x as i16),
        };
        ecriture.lancer(async move {
            session::client().conseil_mention_creer(&body).await?;
            Ok("Mention ajoutée.".into())
        });
    });
    view! {
        <details class="eva-details">
            <summary>"Mentions du conseil"</summary>
            <ul class="jvs-liste">
                {mentions.into_iter().map(|m| {
                    let id = m.id;
                    let retirer = Callback::new(move |_| ecriture.lancer(async move {
                        session::client().conseil_mention_archiver(id).await?;
                        Ok("Mention retirée.".into())
                    }));
                    view! {
                        <li class="jvs-ligne">
                            <span>{m.libelle.clone()}</span>
                            <span class="texte-attenue">{if m.nature == "distinction" { "Distinction" } else { "Mise en garde" }}</span>
                            <Bouton variante=Variante::Discret on_click=retirer>"Retirer"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <div class="eva-formulaire">
                <ChampTexte id="cc-mention" libelle="Nouvelle mention" valeur=libelle/>
                <Selection id="cc-mention-nature" libelle="Nature" valeur=nature options=vec![
                    ("distinction".to_string(), "Distinction".to_string()),
                    ("mise_en_garde".to_string(), "Mise en garde".to_string()),
                ]/>
                <ChampTexte id="cc-regle-moy" libelle="Proposer si la moyenne atteint (facultatif)" valeur=regle_moyenne/>
                <ChampTexte id="cc-regle-sous" libelle="Et aucune matière sous (facultatif)" valeur=regle_sous/>
                <ChampTexte id="cc-regle-abs" libelle="Et au plus N demi-journées non justifiées (facultatif)" valeur=regle_absences/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=ajouter>"Ajouter"</Bouton>
            </div>
        </details>
    }
}
