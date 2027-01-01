//! Gestes d'examen : aménagements décidés (`/web/examens/amenagements`) et appliqués à une épreuve, incidents à clore,
//! voisins à séparer. Le serveur décide de tout (droit `examens.session_gerer`, 403 dit à l'écran).
//! Aucune pièce médicale ni diagnostic : une décision ne porte que des codes de mesure.

use ent_types::examens::MesureRefDto;
use ent_web_api::{DecisionAmenagement, MesureDecision, NouvelleDecision};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardeExamens;
use super::gestes_modele::{
    etat_decision, libelle_examen, mesures_saisies, phrase_mesure, EXAMENS_AMENAGEABLES,
};
use super::modele::date_courte;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session as session_web;
use crate::noyau::temps::aujourdhui;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageAmenagementsExamens() -> impl IntoView {
    view! {
        <Title text="Aménagements d'examen"/>
        <GardeExamens titre="Aménagements d'examen"
            sous_titre="Les décisions rendues par l'autorité, élève par élève. Aucune pièce médicale n'est saisie ici.">
            <ContenuAmenagements/>
        </GardeExamens>
    }
}

#[component]
fn ContenuAmenagements() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::EXAMENS>"Examens"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Aménagements"</span>
        </nav>
        <RechercheEleve id="exa-am-eleve" libelle="Élève"
            on_choisir=Callback::new(move |c| eleve.set(Some(c)))/>
        {move || eleve.get().map(|(id, nom)| view! { <DossierEleve eleve=id nom=nom/> })}
    }
}

#[component]
fn DossierEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let decisions = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_decisions(eleve).await }
    });
    let refs = LocalResource::new(|| async { session_web::client().examens_mesures(false).await });
    view! {
        <section aria-labelledby="exa-am-dossier">
            <h2 id="exa-am-dossier" class="vs-section-titre">{format!("Décisions : {nom}")}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match (decisions.get(), refs.get()) {
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { decisions.refetch(); refs.refetch(); })/> }.into_any(),
                (Some(Ok(l)), Some(Ok(r))) => {
                    let vide = l.is_empty();
                    let en_vigueur: Vec<(String, String)> = l
                        .iter()
                        .filter(|d| !d.remplacee)
                        .map(|d| (d.id.to_string(), format!("{} du {}", libelle_examen(&d.examen_code), date_courte(d.decide_le))))
                        .collect();
                    let lignes = r.clone();
                    view! {
                        {vide.then(|| view! { <EtatVide titre="Aucune décision" message="Aucune décision d'aménagement n'est enregistrée pour cet élève."/> })}
                        <ul class="jvs-liste">
                            {l.into_iter().map(|d| view! { <LigneDecision d=d refs=lignes.clone() ecriture=ecriture/> }).collect_view()}
                        </ul>
                        <SaisieDecision eleve=eleve refs=r remplacables=en_vigueur ecriture=ecriture/>
                    }.into_any()
                }
                _ => view! { <Squelette lignes=3 libelle="Chargement des décisions…"/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneDecision(
    d: DecisionAmenagement,
    refs: Vec<MesureRefDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = d.id;
    let etat = etat_decision(&d, aujourdhui());
    let depose = RwSignal::new(
        d.recours_depose_le
            .map(|x| x.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let issue = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let recours_ouvert = !d.remplacee && d.recours_issue.is_none();
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(le) = chrono::NaiveDate::parse_from_str(&depose.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("Indiquez la date du recours.".into()));
            return;
        };
        erreur.set(None);
        let i = issue.get_untracked();
        ecriture.lancer(async move {
            session_web::client()
                .examens_decision_recours(id, le, (!i.is_empty()).then_some(i.as_str()))
                .await?;
            Ok("Recours enregistré.".to_string())
        });
    };
    let en_vigueur = !d.remplacee && d.recours_issue.as_deref() != Some("annulee");
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{format!("{}{}", libelle_examen(&d.examen_code), d.session_libelle.clone().map(|s| format!(" · {s}")).unwrap_or_default())}</h3>
            <Badge libelle=etat ton=if etat == "En vigueur" { TonEtat::Ok } else { TonEtat::Neutre }/>
            <p class="texte-attenue">{format!("{}, le {}{}", d.autorite, date_courte(d.decide_le),
                d.valable_jusqu_au.map(|f| format!(", valable jusqu'au {}", date_courte(f))).unwrap_or_default())}</p>
            <ul>{d.mesures.iter().map(|m| view! { <li>{phrase_mesure(m, &refs)}</li> }).collect_view()}</ul>
            {recours_ouvert.then(|| view! {
                <details>
                    <summary>"Recours"</summary>
                    <form class="exa-formulaire" on:submit=enregistrer novalidate=true>
                        <ChampTexte id=format!("exa-rec-{id}") libelle="Déposé le" valeur=depose genre="date" requis=true/>
                        <Selection id=format!("exa-rec-i-{id}") libelle="Issue" valeur=issue options=vec![
                            (String::new(), "Pas encore connue".to_string()),
                            ("maintenue".to_string(), "Décision maintenue".to_string()),
                            ("modifiee".to_string(), "Décision modifiée".to_string()),
                            ("annulee".to_string(), "Décision annulée".to_string()),
                        ]/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le recours"</Bouton>
                    </form>
                </details>
            })}
            {en_vigueur.then(|| view! { <Reconduire id=id ecriture=ecriture/> })}
        </li>
    }
}

/// Reconduit la décision pour une nouvelle période : mêmes mesures, l'ancienne devient caduque.
#[component]
fn Reconduire(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let le = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let fin = RwSignal::new(String::new());
    let session = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let lire = |v: String| chrono::NaiveDate::parse_from_str(&v, "%Y-%m-%d").ok();
        let Some(decide) = lire(le.get_untracked()) else {
            erreur.set(Some("Indiquez la date de la reconduction.".into()));
            return;
        };
        erreur.set(None);
        let jusqu = lire(fin.get_untracked());
        let s = session.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session_web::client()
                .examens_decision_reconduire(
                    id,
                    decide,
                    jusqu,
                    (!s.is_empty()).then_some(s.as_str()),
                )
                .await?;
            Ok("Décision reconduite.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Reconduire"</summary>
            <form class="exa-formulaire" on:submit=envoyer novalidate=true>
                <ChampTexte id=format!("exa-rc-le-{id}") libelle="Décidée le" valeur=le genre="date" requis=true/>
                <ChampTexte id=format!("exa-rc-fin-{id}") libelle="Valable jusqu'au (facultatif)" valeur=fin genre="date"/>
                <ChampTexte id=format!("exa-rc-s-{id}") libelle="Session (facultatif, sinon la même)" valeur=session/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Reconduire"</Bouton>
            </form>
        </details>
    }
}

fn options_examen() -> Vec<(String, String)> {
    EXAMENS_AMENAGEABLES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[derive(Clone)]
struct ChoixMesure {
    code: String,
    libelle: String,
    unite: String,
    cochee: RwSignal<bool>,
    saisie: RwSignal<String>,
    refusee: RwSignal<bool>,
}

#[component]
fn SaisieDecision(
    eleve: Uuid,
    refs: Vec<MesureRefDto>,
    remplacables: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let examen = RwSignal::new(EXAMENS_AMENAGEABLES[0].0.to_string());
    let libelle = RwSignal::new(String::new());
    let autorite = RwSignal::new(String::new());
    let decide = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let remplace = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let choix: Vec<ChoixMesure> = refs
        .into_iter()
        .map(|m| ChoixMesure {
            code: m.code,
            libelle: m.libelle,
            unite: m.parametre_unite,
            cochee: RwSignal::new(false),
            saisie: RwSignal::new(String::new()),
            refusee: RwSignal::new(false),
        })
        .collect();
    let sans_referentiel = choix.is_empty();
    let lus = StoredValue::new(choix.clone());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let lecture: Vec<(String, String, bool, String, bool)> = lus.with_value(|l| {
            l.iter()
                .map(|c| {
                    (
                        c.code.clone(),
                        c.unite.clone(),
                        c.cochee.get_untracked(),
                        c.saisie.get_untracked(),
                        c.refusee.get_untracked(),
                    )
                })
                .collect()
        });
        let mesures: Vec<MesureDecision> = match mesures_saisies(&lecture) {
            Ok(m) => m,
            Err(m) => return erreur.set(Some(m)),
        };
        let date = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        let Some(decide_le) = date(&decide.get_untracked()) else {
            return erreur.set(Some("Indiquez la date de la décision.".into()));
        };
        let a = autorite.get_untracked().trim().to_string();
        if a.is_empty() {
            return erreur.set(Some("Indiquez l'autorité qui a décidé.".into()));
        }
        erreur.set(None);
        let n = NouvelleDecision {
            eleve_id: eleve,
            examen_code: examen.get_untracked(),
            session_libelle: Some(libelle.get_untracked().trim().to_string())
                .filter(|s| !s.is_empty()),
            autorite: a,
            decide_le,
            valable_jusqu_au: date(&fin.get_untracked()),
            mesures,
            remplace: Uuid::parse_str(&remplace.get_untracked()).ok(),
        };
        ecriture.lancer(async move {
            session_web::client()
                .examens_decision_enregistrer(&n)
                .await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let options_remplace: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucune".to_string()))
            .chain(remplacables)
            .collect();
    view! {
        <section aria-labelledby="exa-am-nouvelle">
            <h3 id="exa-am-nouvelle" class="vs-section-titre">"Enregistrer une décision"</h3>
            {sans_referentiel.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Le référentiel des mesures est vide."/>
                <p><a href=navigation::EXAMENS_REGLAGES>"Le charger dans les règles et référentiels"</a></p>
            })}
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="exa-am-examen" libelle="Examen" valeur=examen options=options_examen() requis=true/>
                <ChampTexte id="exa-am-session" libelle="Session (facultatif)" valeur=libelle aide="Par exemple « juin 2027 »."/>
                <ChampTexte id="exa-am-autorite" libelle="Autorité qui a décidé" valeur=autorite requis=true/>
                <ChampTexte id="exa-am-le" libelle="Décidée le" valeur=decide genre="date" requis=true/>
                <ChampTexte id="exa-am-fin" libelle="Valable jusqu'au (facultatif)" valeur=fin genre="date"/>
                <Selection id="exa-am-remplace" libelle="Remplace la décision" valeur=remplace options=options_remplace/>
                <fieldset>
                    <legend>"Mesures"</legend>
                    {choix.into_iter().map(|c| view! { <LigneChoix c=c/> }).collect_view()}
                </fieldset>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la décision"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn LigneChoix(c: ChoixMesure) -> impl IntoView {
    let ChoixMesure {
        code,
        libelle,
        unite,
        cochee,
        saisie,
        refusee,
    } = c;
    let aide = match unite.as_str() {
        "fraction" => Some("Pourcentage ou fraction (1/3 au plus)"),
        "minutes" => Some("Minutes"),
        _ => None,
    };
    let libelle_refus = format!("Refusée : {libelle}");
    let libelle_valeur = format!("Valeur : {libelle}");
    view! {
        <div>
            <Case id=format!("exa-am-m-{code}") libelle=libelle coche=cochee/>
            {move || {
                let code = code.clone();
                let lv = libelle_valeur.clone();
                let lr = libelle_refus.clone();
                cochee.get().then(|| view! {
                    {aide.map(|a| view! { <ChampTexte id=format!("exa-am-v-{code}") libelle=lv valeur=saisie aide=a/> })}
                    <Case id=format!("exa-am-r-{code}") libelle=lr coche=refusee/>
                })
            }}
        </div>
    }
}

/// Aménagements appliqués aux candidats d'une épreuve : la décision en vigueur à la date de l'épreuve, à défaut le plan.
#[component]
pub fn AmenagementsEpreuve(epreuve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let lus = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session_web::client();
            let l = c.examens_mesures_appliquees(epreuve).await?;
            let refs = c.examens_mesures(true).await.unwrap_or_default();
            Ok::<_, ent_web_api::ApiError>((l, refs))
        }
    });
    let appliquer = move |_| {
        ecriture.lancer(async move {
            let n = session_web::client()
                .examens_mesures_appliquer(epreuve)
                .await?;
            Ok(format!(
                "Aménagements appliqués : {n} candidat(s) concerné(s)."
            ))
        });
    };
    view! {
        <section aria-labelledby="exa-ep-am">
            <h2 id="exa-ep-am" class="vs-section-titre">"Aménagements de l'épreuve"</h2>
            <p class="texte-attenue">"L'application reprend la décision en vigueur de chaque candidat, à défaut son plan (PAP, PPS). Elle pilote les salles à part et l'heure de fin ; le contrôle du plan signale une mesure non servie."</p>
            <RetourEcriture ecriture=ecriture/>
            <p><a href="/web/examens/amenagements">"Saisir les décisions"</a></p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(appliquer)>"Appliquer les aménagements"</Bouton>
            {move || match lus.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des aménagements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lus.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucun aménagement appliqué"/> }.into_any(),
                Some(Ok((l, refs))) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|c| view! {
                            <li class="jvs-ligne">
                                <strong>{format!("{} {}", c.prenom, c.nom)}</strong>
                                <ul>{c.mesures.iter().map(|m| {
                                    let (candidat, code, non) = (c.candidat_id, m.code.clone(), m.non_utilisee);
                                    view! {
                                        <li>
                                            {format!("{}{}", phrase_mesure(m, &refs), if m.source == "pap_pps" { " (plan de l'élève)" } else { "" })} " "
                                            {non.then(|| view! { <Badge libelle="Non utilisée" ton=TonEtat::Avertissement/> })} " "
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let code = code.clone();
                                                ecriture.lancer(async move {
                                                    session_web::client().examens_mesure_non_utilisee(epreuve, candidat, &code, !non).await?;
                                                    Ok("Enregistré.".to_string())
                                                });
                                            })>{if non { "Annuler" } else { "Non utilisée" }}</Bouton>
                                        </li>
                                    }
                                }).collect_view()}</ul>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Incidents signalés pendant l'épreuve (le signalement se fait depuis le mobile du surveillant) : la gestion les clôt.
#[component]
pub fn IncidentsEpreuve(epreuve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let incidents = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_incidents(epreuve).await }
    });
    view! {
        <section aria-labelledby="exa-inc">
            <h2 id="exa-inc" class="vs-section-titre">"Incidents"</h2>
            <RetourEcriture ecriture=ecriture/>
            <TempsCompense epreuve=epreuve ecriture=ecriture/>
            {move || match incidents.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des incidents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| incidents.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun incident" message="Les surveillants signalent un incident depuis leur téléphone."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|i| {
                            let id = i.id;
                            let demande = RwSignal::new(false);
                            let clos = i.clos_le.is_some();
                            view! {
                                <li class="jvs-ligne exa-ligne">
                                    <h3 class="exa-ligne__titre">{i.nature.replace('_', " ")}</h3>
                                    <Badge libelle=if clos { "Clos" } else { "Ouvert" } ton=if clos { TonEtat::Neutre } else { TonEtat::Avertissement }/>
                                    <p>{i.description.clone()}</p>
                                    <p class="texte-attenue">{format!("Signalé le {}", date_heure_paris(i.signale_le))}</p>
                                    {(!clos).then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(true))>"Clore"</Bouton>
                                        <Confirmation ouvert=demande id=format!("exa-inc-{id}") titre="Clore cet incident ?"
                                            message="La clôture est définitive." libelle_confirmer="Clore"
                                            on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                session_web::client().examens_incident_clore(id).await?;
                                                Ok("Incident clos.".to_string())
                                            }))/>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// EXA-229 : rendre aux candidats d'une salle le temps perdu par une interruption.
#[component]
fn TempsCompense(epreuve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let salles =
        LocalResource::new(
            move || async move { session_web::client().examens_salles(epreuve).await },
        );
    let salle = RwSignal::new(String::new());
    let minutes = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(sid), Ok(m)) = (
            salle.get_untracked().parse::<Uuid>(),
            minutes.get_untracked().trim().parse::<i32>(),
        ) else {
            erreur.set(Some(
                "Choisissez la salle et un nombre de minutes.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let texte = motif.get_untracked();
        ecriture.lancer(async move {
            session_web::client()
                .examens_temps_compenser(sid, m, &texte)
                .await?;
            Ok("Temps rendu : la fin de la salle est repoussée.".to_string())
        });
    };
    view! {
        {move || match salles.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
                    .chain(l.iter().map(|s| (s.id.to_string(), s.libelle.clone())))
                    .collect();
                view! {
                    <form class="exa-formulaire" on:submit=envoyer novalidate=true>
                        <h3 class="vs-section-titre">"Interruption : rendre le temps"</h3>
                        <Selection id="exa-tc-salle".to_string() libelle="Salle".to_string() valeur=salle options=options/>
                        <ChampTexte id="exa-tc-min" libelle="Minutes à rendre (1 à 120)" valeur=minutes requis=true/>
                        <ChampTexte id="exa-tc-motif" libelle="Motif" valeur=motif requis=true/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Rendre le temps"</Bouton>
                    </form>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

/// Paires d'élèves à ne jamais placer côte à côte (session entière).
#[component]
pub fn VoisinsSession(session: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let paires = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_voisins(session).await }
    });
    let premier = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |(b, nom_b): (Uuid, String)| {
        let Some((a, _)) = premier.get_untracked() else {
            premier.set(Some((b, nom_b)));
            return;
        };
        premier.set(None);
        ecriture.lancer(async move {
            session_web::client()
                .examens_voisins_ajouter(session, a, b)
                .await?;
            Ok("Paire à séparer enregistrée.".to_string())
        });
    });
    view! {
        <section aria-labelledby="exa-voisins">
            <h2 id="exa-voisins" class="vs-section-titre">"Élèves à séparer"</h2>
            <p class="texte-attenue">"Le placement évite de les asseoir côte à côte. La liste n'est lue que par la gestion."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match paires.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des paires…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paires.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|p| {
                            let (a, b) = (p.eleve_a_id, p.eleve_b_id);
                            let phrase = format!("{} et {}", p.nom_a, p.nom_b);
                            view! {
                                <li class="jvs-ligne">
                                    <span>{phrase.clone()}</span>
                                    <Bouton variante=Variante::Discret libelle_accessible=format!("Ne plus séparer {phrase}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session_web::client().examens_voisins_retirer(session, a, b).await?;
                                            Ok("Paire retirée.".to_string())
                                        }))>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || premier.get().map(|(_, n)| view! { <p role="status">{format!("Premier élève : {n}. Choisissez le second.")}</p> })}
            <RechercheEleve id="exa-voisin-recherche" libelle="Ajouter une paire : chercher un élève" on_choisir=choisir/>
        </section>
    }
}
