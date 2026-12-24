//! Fin de période (socle 21, lot V8a) : `/web/evaluations/fin-de-periode` — état de saisie et relances, aperçu et arrêt
//! des notes, date d'arrêt, clôture des appréciations, réouverture motivée, contrôle de 3ᵉ et clôture de la période.
//!
//! Règles d'écran : **l'arrêt des notes publie tout** (R-V9) et l'écran le dit avant le geste, avec ce qui sera publié,
//! les cases vides et les avertissements ; les relances sont des faits (des nombres), jamais un nom d'élève ; une
//! réouverture est motivée, bornée à un mois et journalisée. Les droits (direction), les états et les refus sont ceux du
//! serveur, que l'écran montre tels quels. Les corrections après l'arrêt et les instantanés viennent au lot V8b.

pub mod modele;

use ent_types::evaluations_v8::{
    ApercuArretDto, Controle3eDto, DemandeCorrectionDto, EtatSaisieDto, InstantanesDto,
    LigneJournalCorrectionDto, ManquesProfesseurDto, ReouvertureDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Dialogue, EnTetePage, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use self::modele::{
    corps_decision_correction, corps_relance, corps_reouverture, date_arret, libelle_etat_classe,
    libelle_etat_demande, motif_reprise, peut_arreter, peut_clore_appreciations, phrase_changement,
    phrase_effet, phrase_effet_demande, phrase_jours_avant_arret, phrase_manques, ton_etat_classe,
    VERS_REOUVERTURE,
};
use super::evaluations::ChoixPeriode;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

fn ton(code: &str) -> TonEtat {
    match ton_etat_classe(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PageFinDePeriode() -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let periode = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    view! {
        <Title text="Fin de période"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Fin de période".to_string()
            sous_titre="Où en est la saisie, arrêter les notes, clore les appréciations, rouvrir en cas d'erreur.".to_string()
        />
        {move || match periodes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <div class="jvs-barre"><ChoixPeriode valeur=periode periodes=l/></div> }.into_any(),
        }}
        {move || match classes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(l.into_iter().map(|c| (c.id.to_string(), c.libelle)))
                    .collect();
                view! { <Selection id="fin-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
            }
        }}
        {move || match (Uuid::parse_str(&periode.get()).ok(), Uuid::parse_str(&classe.get()).ok()) {
            (Some(p), Some(c)) => view! { <Classe periode=p classe=c/> }.into_any(),
            _ => view! { <p class="texte-attenue">"Choisissez une période et une classe."</p> }.into_any(),
        }}
    }
}

#[component]
fn Classe(periode: Uuid, classe: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <EtatSaisie periode=periode classe=classe version=version ecriture=ecriture/>
        <Arret periode=periode classe=classe version=version ecriture=ecriture/>
        <Cloture periode=periode classe=classe version=version ecriture=ecriture/>
        <Reouverture periode=periode classe=classe version=version ecriture=ecriture/>
        <Instantanes periode=periode classe=classe version=version ecriture=ecriture/>
        <JournalCorrections periode=periode classe=classe version=version/>
    }
}

// ═══════════════════════════ État de saisie ═══════════════════════════

#[component]
fn EtatSaisie(
    periode: Uuid,
    classe: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva8_etat_saisie(periode, classe).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="fin-saisie">
            <h2 id="fin-saisie" class="vs-section-titre">"État de la saisie"</h2>
            {move || match etat.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de l'état de la saisie…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
                Some(Ok(e)) => view! { <ContenuSaisie e=e periode=periode classe=classe ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuSaisie(
    e: EtatSaisieDto,
    periode: Uuid,
    classe: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    let a_relancer = e
        .professeurs
        .iter()
        .any(ManquesProfesseurDto::a_des_manques);
    let relancer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva8_relancer(periode, classe, &corps_relance(vec![]))
                .await
                .map(|l| format!("{} relance(s) envoyée(s).", l.len()))
        });
    };
    view! {
        <p>
            <Badge libelle=libelle_etat_classe(&e.etat) ton=ton(&e.etat)/>
            " "{phrase_jours_avant_arret(e.jours_avant_arret)}
            {e.date_arret.map(|d| format!(" ({})", date_longue(d)))}
        </p>
        <p class="texte-attenue">
            {format!("{} élèves", e.eleves)}
            {e.date_conseil.map(|d| format!(" · conseil de classe le {}", date_longue(d)))}
            {(e.cours_sans_evaluation > 0).then(|| format!(" · {} cours sans évaluation", e.cours_sans_evaluation))}
        </p>
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Cours de la classe : évaluations, non publiées, cases vides, appréciations manquantes"</caption>
            <thead>
                <tr>
                    <th scope="col">"Cours"</th>
                    <th scope="col">"Évaluations"</th>
                    <th scope="col">"Non publiées"</th>
                    <th scope="col">"Cases vides"</th>
                    <th scope="col">"Appréciations manquantes"</th>
                </tr>
            </thead>
            <tbody>
                {e.cours.iter().map(|c| view! {
                    <tr>
                        <th scope="row">{c.libelle.clone()}</th>
                        <td>{c.evaluations}</td>
                        <td>{c.non_publiees}</td>
                        <td>{c.cases_vides}</td>
                        <td>{c.appreciations_manquantes}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        {a_relancer.then(|| view! {
            <h3>"Ce qui manque, professeur par professeur"</h3>
            <ul class="dis-personnes">
                {e.professeurs.iter().filter(|p| p.a_des_manques()).map(|p| view! {
                    <li class="dis-personne">
                        <p>{phrase_manques(p)}</p>
                        {p.relance_aujourdhui.then(|| view! { <p class="texte-attenue">"Une relance est déjà partie aujourd'hui."</p> })}
                    </li>
                }).collect_view()}
            </ul>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(relancer)>"Relancer les professeurs concernés"</Bouton>
            </div>
            <p class="texte-attenue">"La relance est un message qui dit ce qui manque, en nombres : aucun nom d'élève n'y figure."</p>
        })}
    }
}

// ═══════════════════════════ Arrêt des notes ═══════════════════════════

#[component]
fn Arret(periode: Uuid, classe: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let apercu = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva8_apercu_arret(periode, classe).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="fin-arret">
            <h2 id="fin-arret" class="vs-section-titre">"Arrêt des notes"</h2>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de l'aperçu de l'arrêt…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                Some(Ok(a)) => view! { <ContenuArret a=a periode=periode classe=classe ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuArret(
    a: ApercuArretDto,
    periode: Uuid,
    classe: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let ouvert_date = RwSignal::new(false);
    let ouvert_appr = RwSignal::new(false);
    let date = RwSignal::new(String::new());
    let arreter_possible = peut_arreter(&a.etat);
    let clore_possible = peut_clore_appreciations(&a.etat);
    let publie_suspendues = a.arret_auto_publie_suspendues;
    let regler = move |ev| {
        let coche = event_target_checked(&ev);
        ecriture.lancer(async move {
            session::client()
                .eva8_regler_arret_auto(periode, coche)
                .await
                .map(|_| "Réglage enregistré.".to_string())
        });
    };
    let arreter = move |_| {
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .eva8_arreter(periode, vec![classe])
                .await
                .map(|l| {
                    let n: i64 = l.iter().map(|g| g.publiees).sum();
                    format!("Notes arrêtées : {n} évaluation(s) publiée(s).")
                })
        });
    };
    let fixer = move |_| match date_arret(&date.get()) {
        Ok(d) => {
            ouvert_date.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva8_date_arret(periode, vec![classe], d)
                    .await
                    .map(|_| "Date d'arrêt enregistrée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let clore = move |_| {
        ouvert_appr.set(false);
        ecriture.lancer(async move {
            session::client()
                .eva8_clore_appreciations(periode, vec![classe])
                .await
                .map(|_| "Appréciations closes.".to_string())
        });
    };
    view! {
        <p>
            <Badge libelle=libelle_etat_classe(&a.etat) ton=ton(&a.etat)/>
            {format!(" · {} élèves · {} évaluation(s) à publier · {} case(s) vide(s)", a.eleves, a.a_publier, a.cases_vides)}
            {a.date_arret.map(|d| format!(" · arrêt prévu le {}", date_longue(d)))}
        </p>
        {a.avertissements.iter().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m.clone()/> }).collect_view()}
        <ul class="dis-personnes">
            {a.evaluations.iter().map(|e| view! {
                <li class="dis-personne">
                    <p>
                        <strong>{e.titre.clone()}</strong>{format!(" — {}", date_longue(e.date_eval))}
                    </p>
                    <p class="texte-attenue">
                        {format!("{} cas concerné(s), {} case(s) vide(s)", e.concernes, e.cases_vides)}
                        {e.a_publier.then_some(if arreter_possible { " · sera publiée" } else { " · non publiée" })}
                        {e.retiree.then_some(" · retirée pour vérification")}
                        {e.en_cours_de_correction.then_some(" · en cours de correction")}
                        {e.attend_autres_classes.then_some(" · attend l'arrêt des autres classes de son public")}
                    </p>
                </li>
            }).collect_view()}
        </ul>
        <div class="dis-actions">
            {arreter_possible.then(|| view! {
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert.set(true))>"Arrêter les notes de la classe"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_date.set(true))>"Fixer la date d'arrêt"</Bouton>
            })}
            {clore_possible.then(|| view! {
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert_appr.set(true))>"Clore les appréciations"</Bouton>
            })}
        </div>
        <p>
            <label>
                <input type="checkbox" id="fin-arret-auto-suspendues" prop:checked=publie_suspendues on:change=regler/>
                " L'arrêt automatique publie aussi les évaluations retirées ou en correction"
            </label>
        </p>
        <p class="texte-attenue">
            "Décoché (conseillé) : à la date d'arrêt, ces évaluations restent non publiées, ne comptent pas dans les moyennes et la direction est prévenue. Quand vous arrêtez vous-même les notes, elles sont toujours publiées. Vaut pour l'année de la période, sans effet sur les classes déjà arrêtées."
        </p>
        <Dialogue ouvert=ouvert titre="Arrêter les notes".to_string() id="fin-dialogue-arret".to_string()>
            <p>"L'arrêt publie tout : la famille et le bulletin compteront les mêmes évaluations. Les cases vides restent vides."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(arreter)>"Arrêter les notes"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=ouvert_date titre="Date d'arrêt".to_string() id="fin-dialogue-date".to_string()>
            <p>"L'arrêt automatique suivra cette date pour cette classe."</p>
            <ChampTexte id="fin-date".to_string() libelle="Date d'arrêt".to_string() valeur=date genre="date" requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_date.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(fixer)>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=ouvert_appr titre="Clore les appréciations".to_string() id="fin-dialogue-appr".to_string()>
            <p>"Les appréciations ne seront plus modifiables, sauf réouverture motivée."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_appr.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(clore)>"Clore"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════ Clôture de la période (contrôle de 3ᵉ) ═══════════════════════════

#[component]
fn Cloture(
    periode: Uuid,
    classe: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let controle = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva8_controle_3e(periode, classe).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="fin-cloture">
            <h2 id="fin-cloture" class="vs-section-titre">"Clôture de la période"</h2>
            {move || match controle.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du contrôle de fin de période…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| controle.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <ContenuCloture c=c periode=periode classe=classe ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuCloture(
    c: Controle3eDto,
    periode: Uuid,
    classe: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let clore = move |_| {
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .eva8_clore_periode(periode, classe)
                .await
                .map(|_| "Période close.".to_string())
        });
    };
    view! {
        {c.applicable.then(|| view! {
            <p class="texte-attenue">"Contrôle de fin d'année de 3ᵉ : chaque enseignement obligatoire doit avoir sa moyenne annuelle."</p>
        })}
        {(!c.manques.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre=format!("{} enseignement(s) obligatoire(s) sans moyenne annuelle", c.manques.len())>
                <ul>{c.manques.iter().map(|m| view! { <li>{m.matiere.clone()}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {(!c.cloture_permise).then(|| view! {
            <p class="texte-attenue">"La clôture n'est pas permise tant que ce contrôle n'est pas satisfait."</p>
        })}
        <div class="dis-actions">
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert.set(true))>"Clore la période"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Clore la période".to_string() id="fin-dialogue-cloture".to_string()>
            <p>"La période est close pour cette classe. Le serveur refuse la clôture si le contrôle n'est pas satisfait."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(clore)>"Clore la période"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════ Réouverture ═══════════════════════════

#[component]
fn Reouverture(
    periode: Uuid,
    classe: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let journal = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva8_reouvertures(periode, classe).await }
    });
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let vers = RwSignal::new("ouverte".to_string());
    let confirmer = move |_| match corps_reouverture(
        classe,
        &motif.get(),
        &fin.get(),
        &vers.get(),
        aujourdhui(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva8_rouvrir(periode, &corps)
                    .await
                    .map(|_| "Classe rouverte.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let choix: Vec<(String, String)> = VERS_REOUVERTURE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section class="ra-section" aria-labelledby="fin-reouv">
            <h2 id="fin-reouv" class="vs-section-titre">"Réouverture"</h2>
            <p class="texte-attenue">"Pour corriger une erreur après l'arrêt : motif écrit, durée d'un mois au plus, tout est journalisé."</p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Rouvrir la classe"</Bouton>
            </div>
            {move || match journal.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du journal des réouvertures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune réouverture."</p> }.into_any(),
                Some(Ok(l)) => view! { <JournalReouvertures l=l/> }.into_any(),
            }}
            <Dialogue ouvert=ouvert titre="Rouvrir la classe".to_string() id="fin-dialogue-reouv".to_string()>
                <ZoneTexte id="fin-reouv-motif".to_string() libelle="Motif (au moins 10 caractères)".to_string() valeur=motif requis=true/>
                <ChampTexte id="fin-reouv-fin".to_string() libelle="Dernier jour de la réouverture".to_string() valeur=fin genre="date" requis=true/>
                <Selection id="fin-reouv-vers" libelle="Ce qui se rouvre" valeur=vers options=choix/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Rouvrir"</Bouton>
                </div>
            </Dialogue>
        </section>
    }
}

#[component]
fn JournalReouvertures(l: Vec<ReouvertureDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|r| view! {
                <li class="dis-personne">
                    <p>{format!("{} → {} jusqu'au {}", libelle_etat_classe(&r.etat_avant), libelle_etat_classe(&r.etat_apres), date_longue(r.jusqu_au))}</p>
                    <p class="dis-recit">{r.motif.clone()}</p>
                    <p class="texte-attenue">
                        {format!("Le {}", date_heure_paris(r.le))}
                        {r.refermee_le.map(|d| format!(" · refermée le {}", date_heure_paris(d)))}
                    </p>
                </li>
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════ Instantanés et journal des corrections (V8b) ═══════════════════════════

#[component]
fn Instantanes(
    periode: Uuid,
    classe: Uuid,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva8_instantanes(periode, classe).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="fin-instant">
            <h2 id="fin-instant" class="vs-section-titre">"Instantanés d'arrêt"</h2>
            <p class="texte-attenue">"Chaque correction, rattrapage ou réouverture produit une nouvelle version : rien n'est jamais réécrit."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des instantanés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(i)) => view! { <ContenuInstantanes i=i periode=periode classe=classe ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuInstantanes(
    i: InstantanesDto,
    periode: Uuid,
    classe: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let confirmer = move |_| match motif_reprise(&motif.get()) {
        Ok(m) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva8_reprendre_instantane(periode, classe, &m)
                    .await
                    .map(|r| {
                        if r.nouvelle {
                            format!("Instantané repris : version {}.", r.version)
                        } else {
                            format!("Rien n'a changé : la version {} reste à jour.", r.version)
                        }
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        {(!i.a_jour).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Une note ou une appréciation a changé depuis la dernière version.".to_string()/>
        })}
        {i.versions.is_empty().then(|| view! { <p class="texte-attenue">"Aucun instantané : la classe n'est pas arrêtée."</p> })}
        <ul class="dis-personnes">
            {i.versions.iter().map(|v| view! {
                <li class="dis-personne">
                    <p><strong>{format!("Version {}", v.version)}</strong>{format!(" — {}", date_heure_paris(v.pris_le))}</p>
                    <p class="texte-attenue">
                        {format!("{} moyennes, {} appréciations", v.lignes, v.appreciations)}
                        {v.motif.clone().map(|m| format!(" · {m}"))}
                        {v.pris_par.is_none().then_some(" · pris par le passage automatique")}
                    </p>
                </li>
            }).collect_view()}
        </ul>
        {(!i.versions.is_empty()).then(|| view! {
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Reprendre l'instantané"</Bouton>
            </div>
        })}
        <Dialogue ouvert=ouvert titre="Reprendre l'instantané".to_string() id="fin-dialogue-instant".to_string()>
            <p>"Une nouvelle version est créée si l'état a changé ; sinon la version actuelle reste."</p>
            <ZoneTexte id="fin-instant-motif".to_string() libelle="Motif".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Reprendre"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn JournalCorrections(periode: Uuid, classe: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .eva8_journal_corrections(periode, classe)
                .await
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="fin-journal">
            <h2 id="fin-journal" class="vs-section-titre">"Journal des corrections"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du journal des corrections…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune correction depuis l'arrêt."</p> }.into_any(),
                Some(Ok(l)) => view! { <TableJournal l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableJournal(l: Vec<LigneJournalCorrectionDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Corrections après l'arrêt : date, évaluation, changement, motif"</caption>
            <thead>
                <tr>
                    <th scope="col">"Le"</th>
                    <th scope="col">"Évaluation"</th>
                    <th scope="col">"Changement"</th>
                    <th scope="col">"Motif"</th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|c| view! {
                    <tr>
                        <td>{date_heure_paris(c.le)}</td>
                        <th scope="row">{c.titre.clone()}</th>
                        <td>{phrase_changement(c.statut_avant.as_deref(), c.valeur_avant_m, &c.statut_apres, c.valeur_apres_m)}</td>
                        <td>{c.motif.clone().unwrap_or_default()}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════ Demandes de correction (direction) ═══════════════════════════

#[component]
pub fn PageCorrections() -> impl IntoView {
    let toutes = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let t = toutes.get();
        let _ = version.get();
        async move { session::client().eva8_demandes(t).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Corrections après l'arrêt"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Corrections après l'arrêt".to_string()
            sous_titre="Après l'arrêt, le professeur demande, la direction décide en voyant l'effet sur les moyennes.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <ent_web_ui::Case id="cor-toutes".to_string() libelle="Voir aussi les demandes closes".to_string() coche=toutes/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des demandes de correction…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <ent_web_ui::EtatVide titre="Aucune demande" message="Aucune demande de correction à traiter."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|d| view! { <LigneDemande d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneDemande(d: DemandeCorrectionDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let en_attente = d.etat == "en_attente";
    let de_moi = d.de_moi;
    let ouvert = RwSignal::new(false);
    let accepter = RwSignal::new(true);
    let motif = RwSignal::new(String::new());
    let effet = RwSignal::new(None::<String>);
    let voir_effet = move |_| {
        leptos::task::spawn_local(async move {
            let t = match session::client().eva8_effet(id).await {
                Ok(e) => {
                    let mut v = vec![phrase_effet(
                        (e.matiere_avant_m, e.matiere_apres_m),
                        (e.generale_avant_m, e.generale_apres_m),
                    )];
                    if !e.seuils_franchis_m.is_empty() {
                        v.push("Un seuil signalé est franchi par la moyenne générale.".to_string());
                    }
                    v.extend(e.messages);
                    v.join(" · ")
                }
                Err(err) => err.to_string(),
            };
            effet.set(Some(t));
        });
    };
    let confirmer = move |_| match corps_decision_correction(accepter.get(), &motif.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva8_decider(id, &corps)
                    .await
                    .map(|r| format!("Demande {}.", libelle_etat_demande(&r.etat).to_lowercase()))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva8_retirer_demande(id)
                .await
                .map(|_| "Demande retirée.".to_string())
        });
    };
    let ton = match d.etat.as_str() {
        "acceptee" => TonEtat::Ok,
        "en_attente" => TonEtat::Avertissement,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    };
    let proposition = d
        .statut_propose
        .as_deref()
        .map(|s| match (s, d.valeur_proposee_m) {
            ("note", Some(v)) => format!("Proposition : {}", modele::points(v)),
            (s, _) => format!("Proposition : {}", modele::libelle_statut_resultat(s)),
        });
    view! {
        <li class="dis-personne">
            <p><Badge libelle=libelle_etat_demande(&d.etat).to_string() ton=ton/>{format!(" demandée le {}", date_heure_paris(d.cree_le))}</p>
            {proposition.map(|p| view! { <p><strong>{p}</strong></p> })}
            <p class="dis-recit">{d.motif.clone()}</p>
            <p class="texte-attenue">{phrase_effet_demande(&d)}</p>
            {d.decision_motif.clone().map(|m| view! { <p><strong>"Décision : "</strong>{m}</p> })}
            {move || effet.get().map(|t| view! { <Alerte niveau=Niveau::Info titre=t/> })}
            {en_attente.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new(voir_effet)>"Voir l'effet sur les moyennes"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| { accepter.set(true); ouvert.set(true); })>"Accepter"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| { accepter.set(false); ouvert.set(true); })>"Refuser"</Bouton>
                    {de_moi.then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer ma demande"</Bouton> })}
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Décision sur la demande".to_string() id=format!("cor-dialogue-{id}")>
                <p>"Un refus est motivé ; pour une acceptation le motif est repris au journal. Le serveur recalcule l'effet à l'instant."</p>
                <ZoneTexte id=format!("cor-motif-{id}") libelle="Motif".to_string() valeur=motif/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Valider"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}
