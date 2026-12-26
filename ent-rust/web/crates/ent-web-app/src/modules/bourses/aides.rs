//! `/web/bourses/aides` : aides locales (dispositifs, plafonds, attributions), quotient familial et pilotage d'une campagne
//! (droit `bourses.gerer`, jugé par le serveur). Le pilotage ne montre aucun nom. Le règlement d'une aide n'est lu par les
//! familles qu'une fois publié.

use ent_web_api::{ApiError, DispositifAide, FiltreListeEleves, PilotageBourses};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{centimes_borne, duree_lisible, euros, options, CIBLES_AIDE, FINANCEURS};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_AIDES: &str = "/web/bourses/aides";

const PLAFOND_ELEVE_MAX: i64 = 5_000_000;
const BUDGET_MAX: i64 = 100_000_000;

#[component]
pub fn PageAidesLocales() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Aides locales"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Aides locales, quotient et pilotage".to_string()
            sous_titre="Dispositifs des financeurs locaux, quotient familial et suivi de la campagne.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let dispositifs =
        LocalResource::new(|| async { session::client().bourses_dispositifs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dispositifs.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/bourses">"← Bourses nationales"</a></p>
        <Pilotage/>
        {move || match dispositifs.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des dispositifs…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de gérer les bourses."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dispositifs.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <section class="fgc-section" aria-labelledby="brs-dispositifs">
                    <h2 id="brs-dispositifs" class="vs-section-titre">"Dispositifs locaux"</h2>
                    <NouveauDispositif ecriture=ecriture/>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun dispositif" message="Créez le dispositif d'un financeur local pour attribuer des aides."/> }.into_any()
                    } else {
                        l.into_iter().map(|d| view! { <Dispositif dispositif=d ecriture=ecriture/> }).collect_view().into_any()
                    }}
                </section>
            }.into_any(),
        }}
        <Quotient/>
    }
}

#[component]
fn Pilotage() -> impl IntoView {
    let campagnes = LocalResource::new(|| async { session::client().bourses_campagnes().await });
    let choisie = RwSignal::new(String::new());
    let vue = LocalResource::new(move || {
        let id = choisie.get().parse::<Uuid>();
        async move {
            match id {
                Ok(id) => session::client().bourses_pilotage(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        <section class="fgc-section" aria-labelledby="brs-pilotage">
            <h2 id="brs-pilotage" class="vs-section-titre">"Pilotage d'une campagne"</h2>
            {move || match campagnes.get() {
                Some(Ok(l)) if !l.is_empty() => {
                    if choisie.get_untracked().is_empty() {
                        choisie.set(l[0].id.to_string());
                    }
                    let o = l.iter().map(|c| (c.id.to_string(), format!("{} — {}", c.annee_scolaire, c.libelle))).collect();
                    view! { <Selection id="brs-pil-campagne" libelle="Campagne" valeur=choisie options=o/> }.into_any()
                }
                _ => ().into_any(),
            }}
            {move || match vue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Ok(Some(p))) => view! {
                    <TableauPilotage p=p/>
                    <p>
                        <a class="ui-btn ui-btn--secondaire"
                           href=format!("/web/api/bourses/campagnes/{}/pilotage.csv", choisie.get())
                           download="pilotage-bourses.csv">"Exporter en CSV (sans aucun nom)"</a>
                    </p>
                }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauPilotage(p: PilotageBourses) -> impl IntoView {
    view! {
        <ul class="pile">
            <li>"Demandes : "<strong>{p.demandes}</strong>" · en instruction : "<strong>{p.instruction}</strong>
                " · accordées : "<strong>{p.accordees}</strong>" · refusées : "<strong>{p.refusees}</strong>
                " · annulées : "<strong>{p.annulees}</strong></li>
            <li>"Dossiers décidés : "<strong>{format!("{} %", p.taux_instruction_pct)}</strong></li>
            <li>"Délai moyen de décision : "<strong>{p.delai_moyen_heures.map(duree_lisible).unwrap_or_else(|| "—".to_string())}</strong></li>
            <li>"Montant accordé : "<strong>{euros(p.montant_accorde_centimes)}</strong>" · primes : "<strong>{euros(p.primes_centimes)}</strong></li>
            <li>"Recours ouverts : "<strong>{p.recours_ouverts}</strong></li>
        </ul>
        {(!p.par_echelon.is_empty()).then(|| view! {
            <table class="vs-tableau">
                <caption>"Montants par échelon"</caption>
                <thead><tr><th scope="col">"Échelon"</th><th scope="col">"Dossiers"</th><th scope="col">"Montant"</th></tr></thead>
                <tbody>
                    {p.par_echelon.iter().map(|e| view! {
                        <tr><td>{e.echelon}</td><td>{e.dossiers}</td><td>{euros(e.montant_centimes)}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
        })}
    }
}

#[component]
fn NouveauDispositif(ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let financeur = RwSignal::new("region".to_string());
    let cible = RwSignal::new("voyage".to_string());
    let plafond = RwSignal::new(String::new());
    let budget = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(p) = centimes_borne(&plafond.get_untracked(), PLAFOND_ELEVE_MAX) else {
            erreur.set(Some(
                "Plafond par élève en euros (au plus 50 000 €).".to_string(),
            ));
            return;
        };
        let b = budget.get_untracked();
        let b = if b.trim().is_empty() {
            None
        } else {
            match centimes_borne(&b, BUDGET_MAX) {
                Ok(v) => Some(v),
                Err(_) => {
                    erreur.set(Some(
                        "Budget en euros (au plus 1 000 000 €), ou vide.".to_string(),
                    ));
                    return;
                }
            }
        };
        erreur.set(None);
        let (a, l, f, c) = (
            annee.get_untracked(),
            libelle.get_untracked(),
            financeur.get_untracked(),
            cible.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .bourses_creer_dispositif(a.trim(), l.trim(), &f, &c, p, b)
                .await?;
            Ok("Dispositif créé.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Nouveau dispositif"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-d-annee" libelle="Année scolaire" valeur=annee aide="Au format 2026-2027." requis=true/>
                <ChampTexte id="brs-d-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <Selection id="brs-d-financeur" libelle="Financeur" valeur=financeur options=options(&FINANCEURS)/>
                <Selection id="brs-d-cible" libelle="Dépense visée" valeur=cible options=options(&CIBLES_AIDE)/>
                <ChampTexte id="brs-d-plafond" libelle="Plafond par élève (€)" valeur=plafond inputmode="decimal" requis=true/>
                <ChampTexte id="brs-d-budget" libelle="Budget du dispositif (€)" valeur=budget inputmode="decimal" aide="Facultatif ; jamais dépassé."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le dispositif"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Dispositif(dispositif: DispositifAide, ecriture: Ecriture) -> impl IntoView {
    let id = dispositif.id;
    let attributions =
        LocalResource::new(move || async move { session::client().bourses_attributions(id).await });
    // Un geste recharge les dispositifs (montant attribué) : la liste se reconstruit avec des attributions fraîches.
    let ecriture_aide = ecriture;
    view! {
        <article class="pile carte">
            <h3>
                {format!("{} — {}", dispositif.libelle, dispositif.annee_scolaire)}" "
                <Badge libelle=if dispositif.publie { "Règlement publié" } else { "Non publié" } ton=if dispositif.publie { TonEtat::Ok } else { TonEtat::Neutre }/>
            </h3>
            <p>{dispositif.financeur_libelle.clone()}" · "{dispositif.cible_libelle.clone()}
               " · plafond par élève : "<strong>{euros(dispositif.plafond_eleve_centimes)}</strong></p>
            <p>"Attribué : "<strong>{euros(dispositif.attribue_centimes)}</strong>
               {dispositif.budget_centimes.map(|b| format!(" sur {}", euros(b)))}
               {dispositif.reste_centimes.map(|r| format!(" (reste {})", euros(r)))}</p>
            {(!dispositif.publie).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().bourses_publier_dispositif(id).await?;
                            Ok("Règlement publié aux familles.".to_string())
                        });
                    })>"Publier le règlement"</Bouton>
                </div>
            })}
            <Attribuer dispositif=id plafond=dispositif.plafond_eleve_centimes ecriture=ecriture_aide/>
            {move || match attributions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| attributions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune aide attribuée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|a| {
                            let (aid, active) = (a.id, a.statut == "accordee");
                            view! {
                                <li>
                                    {format!("{} {} : ", a.eleve_prenom, a.eleve_nom)}<strong>{euros(a.montant_centimes)}</strong>
                                    {a.motif_libelle.clone().map(|m| format!(" — annulée ({m})"))}
                                    {active.then(|| view! {
                                        " "<Bouton variante=Variante::Secondaire en_cours=ecriture_aide.en_cours on_click=Callback::new(move |_| {
                                            ecriture_aide.lancer(async move {
                                                session::client().bourses_annuler_aide(aid, "erreur_de_saisie").await?;
                                                Ok("Aide annulée (erreur de saisie).".to_string())
                                            });
                                        })>"Annuler (erreur de saisie)"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </article>
    }
}

#[component]
fn Attribuer(dispositif: Uuid, plafond: i64, ecriture: Ecriture) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let candidats = candidats_eleves(recherche);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        match centimes_borne(&montant.get_untracked(), plafond) {
            Err(_) => erreur.set(Some(format!(
                "Montant en euros, au plus le plafond par élève ({}).",
                euros(plafond)
            ))),
            Ok(c) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .bourses_attribuer_aide(dispositif, e, c)
                        .await?;
                    Ok("Aide attribuée.".to_string())
                });
            }
        }
    };
    view! {
        <details>
            <summary>"Attribuer une aide"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("brs-a-q-{dispositif}") libelle="Rechercher l'élève" valeur=recherche aide="Au moins deux lettres du nom ou du prénom."/>
                {move || selection_eleve(&format!("brs-a-e-{dispositif}"), candidats.get(), eleve)}
                <ChampTexte id=format!("brs-a-m-{dispositif}") libelle="Montant (€)" valeur=montant inputmode="decimal" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Attribuer"</Bouton>
                </div>
            </form>
        </details>
    }
}

type Candidats =
    LocalResource<Result<Vec<ent_web_api::eleve_synthese_types::EleveLigneDto>, ApiError>>;

fn candidats_eleves(recherche: RwSignal<String>) -> Candidats {
    LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            let f = FiltreListeEleves {
                q,
                limite: 10,
                ..Default::default()
            };
            session::client().eleves_liste(&f).await.map(|r| r.eleves)
        }
    })
}

fn selection_eleve(
    id: &str,
    candidats: Option<Result<Vec<ent_web_api::eleve_synthese_types::EleveLigneDto>, ApiError>>,
    eleve: RwSignal<String>,
) -> AnyView {
    match candidats {
        Some(Ok(l)) if !l.is_empty() => {
            let o = l
                .into_iter()
                .map(|e| {
                    (
                        e.id.to_string(),
                        format!("{} {} {}", e.prenom, e.nom, e.classe.unwrap_or_default()),
                    )
                })
                .collect();
            view! { <Selection id=id.to_string() libelle="Élève" valeur=eleve options=o requis=true/> }.into_any()
        }
        _ => ().into_any(),
    }
}

#[component]
fn Quotient() -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let candidats = candidats_eleves(recherche);
    let versions = LocalResource::new(move || {
        let (e, a) = (eleve.get().parse::<Uuid>(), annee.get());
        async move {
            match e {
                Ok(e) if a.trim().len() == 9 => {
                    session::client().bourses_quotients(e, a.trim()).await
                }
                _ => Ok(Vec::new()),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| versions.refetch()));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        let Ok(q) = valeur.get_untracked().trim().parse::<i32>() else {
            erreur.set(Some(
                "Quotient en euros par mois, nombre entier (0 à 20 000).".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let a = annee.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .bourses_poser_quotient(e, a.trim(), q)
                .await?;
            Ok("Quotient enregistré (nouvelle version).".to_string())
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="brs-quotient">
            <h2 id="brs-quotient" class="vs-section-titre">"Quotient familial"</h2>
            <p class="texte-attenue">
                "Cette valeur sert au suivi des bourses et des aides. Elle ne change pas le tarif des factures : la facturation lit le quotient du foyer payeur."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="brs-q-q" libelle="Rechercher l'élève" valeur=recherche aide="Au moins deux lettres du nom ou du prénom."/>
                {move || selection_eleve("brs-q-eleve", candidats.get(), eleve)}
                <ChampTexte id="brs-q-annee" libelle="Année scolaire" valeur=annee aide="Au format 2026-2027." requis=true/>
                <ChampTexte id="brs-q-valeur" libelle="Quotient (€ par mois)" valeur=valeur inputmode="numeric" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer une nouvelle version"</Bouton>
                </div>
            </form>
            {move || match versions.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul>{l.into_iter().rev().map(|q| view! { <li>{format!("Version {} : {} € par mois", q.version, q.quotient_euros)}</li> }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
