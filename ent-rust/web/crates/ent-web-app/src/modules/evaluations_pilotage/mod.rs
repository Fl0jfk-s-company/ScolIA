//! **Pilotage des évaluations** (socle 21, lot V10 ; `21_EVALUATIONS.md` §17.12, EVA-153, EVA-156, EVA-212 à EVA-218,
//! EVA-279, règle R-V44).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Pilotage : statistiques de période, natures, harmonisation d'un niveau, évaluations non publiées, journal | `/web/evaluations/pilotage` | direction (le serveur reconnaît `periodes.verrouiller`) |
//! | Évaluations communes (liste, création) | `/web/evaluations/communes` | direction ; le professeur voit celles où il a un groupe |
//! | Une évaluation commune : comparaison entre groupes, écarts à l'examen blanc | `/web/evaluations/communes/:id` | idem |
//! | Charge d'évaluations d'une classe, semaine par semaine | `/web/evaluations/charge` | direction, professeur principal, professeurs de la classe |
//!
//! Règles d'écran : **des statistiques, jamais un classement** (R-V44) : l'ordre est celui du serveur (libellés), aucun
//! tri par valeur, aucun rang ; l'anonymat des autres groupes et les seuils d'effectif sont appliqués par le serveur
//! (l'écran affiche ce qu'il reçoit, et dit quand une valeur est masquée) ; chaque consultation de statistiques est
//! journalisée par le serveur, et l'écran le dit ; la charge et les retards sont des faits sans note ; aucune page
//! n'est bloquée côté client sur l'absence d'un droit (le serveur répond 403, `ErreurChargement` l'affiche).

pub mod modele;

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v10::{
    AxeStatistiques, ChargeClasseDto, CommuneDto, ComparaisonCommuneDto, EcartsExamenDto,
    HarmonisationDto, NonPublieesDto, RepartitionNaturesDto, StatistiquesPeriodeDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete, date_heure_paris, date_longue};
use modele::{
    axe_depuis_code, corps_commune, delai_non_publiees, ecart, effectif, extremes, fenetre_charge,
    fenetre_par_defaut, libelle_axe, libelle_vue_journal, mediane, moyenne, phrase_ecart,
    phrase_retard, points, pourcentage, SaisieCommune, AXES,
};

const RACINE: &str = "/web/evaluations";

fn lien_commune(id: Uuid) -> String {
    format!("{RACINE}/communes/{id}")
}

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.last())
        .map(|p| p.id.to_string())
        .unwrap_or_default()
}

fn options_periodes(periodes: &[PeriodeNotesDto]) -> Vec<(String, String)> {
    periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect()
}

fn avertissements(a: &[String]) -> impl IntoView {
    a.iter()
        .map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m.clone()/> })
        .collect_view()
}

const MENTION_JOURNAL: &str =
    "Chaque consultation de ces statistiques est enregistrée (qui, quelle vue, quand), sans aucune valeur.";

// ═══════════════════════════════════ Pilotage (direction) ═══════════════════════════════════

#[component]
pub fn PagePilotage() -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    view! {
        <Title text="Pilotage des évaluations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Pilotage des évaluations".to_string()
            sous_titre="Des statistiques pour piloter, jamais un classement : aucune ligne n'est rangée par valeur.".to_string()
        >
            <LienBouton href=format!("{RACINE}/communes") variante=Variante::Secondaire>"Évaluations communes"</LienBouton>
            <LienBouton href=format!("{RACINE}/charge") variante=Variante::Secondaire>"Charge d'une classe"</LienBouton>
        </EnTetePage>
        <p class="texte-attenue">{MENTION_JOURNAL}</p>
        {move || match periodes.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok(l)) => view! { <PilotageChargee periodes=l/> }.into_any(),
        }}
        <NonPubliees/>
        <Journal/>
    }
}

#[component]
fn PilotageChargee(periodes: Vec<PeriodeNotesDto>) -> impl IntoView {
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let options = options_periodes(&periodes);
    view! {
        <Selection id="evp-periode".to_string() libelle="Période".to_string() valeur=periode options=options/>
        {move || {
            Uuid::parse_str(&periode.get()).ok().map(|p| view! {
                <Statistiques periode=p/>
                <Natures periode=p/>
                <Harmonisation periode=p/>
            })
        }}
    }
}

#[component]
fn Statistiques(periode: Uuid) -> impl IntoView {
    let axe = RwSignal::new(AxeStatistiques::Matiere.as_str().to_string());
    let donnees = LocalResource::new(move || {
        let a = axe_depuis_code(&axe.get());
        async move { session::client().eva10_statistiques(periode, a).await }
    });
    let options: Vec<(String, String)> = AXES
        .iter()
        .map(|(a, l)| (a.as_str().to_string(), l.to_string()))
        .collect();
    view! {
        <section class="classe-section" aria-labelledby="evp-stats">
            <h2 id="evp-stats">"Résultats de la période"</h2>
            <p class="texte-attenue">
                "Chaque ligne résume les moyennes de cours des élèves qu'elle regroupe. Rangées par nom, pas par résultat."
            </p>
            <Selection id="evp-axe".to_string() libelle="Regrouper".to_string() valeur=axe options=options/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des statistiques…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <TableStatistiques d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableStatistiques(d: StatistiquesPeriodeDto) -> impl IntoView {
    let axe = libelle_axe(d.axe.as_str());
    if d.lignes.is_empty() {
        return view! {
            {avertissements(&d.avertissements)}
            <EtatVide titre="Aucun résultat" message="Aucune moyenne n'est encore calculée pour cette période."/>
        }
        .into_any();
    }
    view! {
        {avertissements(&d.avertissements)}
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">{format!("Statistiques de la période, {axe} : cours, évaluations, élèves, moyenne, médiane, extrêmes")}</caption>
            <thead>
                <tr>
                    <th scope="col">"Libellé"</th>
                    <th scope="col">"Cours"</th>
                    <th scope="col">"Évaluations"</th>
                    <th scope="col">"Élèves"</th>
                    <th scope="col">"Moyenne"</th>
                    <th scope="col">"Médiane"</th>
                    <th scope="col">"Plus bas à plus haut"</th>
                </tr>
            </thead>
            <tbody>
                {d.lignes.into_iter().map(|l| view! {
                    <tr>
                        <th scope="row">{l.libelle.clone()}</th>
                        <td>{l.cours}</td>
                        <td>{l.evaluations}</td>
                        <td>{effectif(&l.stats)}</td>
                        <td>{moyenne(&l.stats)}</td>
                        <td>{mediane(&l.stats)}</td>
                        <td>{extremes(&l.stats)}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
    .into_any()
}

#[component]
fn Natures(periode: Uuid) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().eva10_natures(periode).await });
    view! {
        <section class="classe-section" aria-labelledby="evp-natures">
            <h2 id="evp-natures">"Types d'évaluations"</h2>
            <p class="texte-attenue">"Pour équilibrer le projet d'évaluation : combien d'évaluations de chaque nature, et quel poids."</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la répartition…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <TableNatures d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableNatures(d: RepartitionNaturesDto) -> impl IntoView {
    if d.lignes.is_empty() {
        return view! { <EtatVide titre="Aucune évaluation" message="Aucune évaluation notée dans cette période."/> }.into_any();
    }
    view! {
        {avertissements(&d.avertissements)}
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">"Répartition par nature : évaluations, notes, part des coefficients, moyenne des évaluations"</caption>
            <thead>
                <tr>
                    <th scope="col">"Nature"</th>
                    <th scope="col">"Évaluations"</th>
                    <th scope="col">"Notes"</th>
                    <th scope="col">"Part des coefficients"</th>
                    <th scope="col">"Moyenne des évaluations"</th>
                </tr>
            </thead>
            <tbody>
                {d.lignes.into_iter().map(|l| view! {
                    <tr>
                        <th scope="row">{l.libelle.clone()}</th>
                        <td>{l.evaluations}</td>
                        <td>{l.notes}</td>
                        <td>{pourcentage(l.part_coefficients_m)}</td>
                        <td>{moyenne(&l.moyennes_evaluations)}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
    .into_any()
}

#[component]
fn Harmonisation(periode: Uuid) -> impl IntoView {
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    view! {
        <section class="classe-section" aria-labelledby="evp-harmo">
            <h2 id="evp-harmo">"Harmonisation d'un niveau"</h2>
            <p class="texte-attenue">
                "Matière par matière, l'écart de chaque classe à la moyenne du niveau. Aucun nom de professeur n'apparaît."
            </p>
            {move || match niveaux.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des niveaux…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| niveaux.refetch())/>
                }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un niveau…".to_string()))
                        .chain(l.into_iter().filter(|n| n.actif).map(|n| (n.id.to_string(), n.libelle)))
                        .collect();
                    view! { <HarmonisationNiveau periode=periode options=options/> }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn HarmonisationNiveau(periode: Uuid, options: Vec<(String, String)>) -> impl IntoView {
    let niveau = RwSignal::new(String::new());
    let donnees = LocalResource::new(move || {
        let n = Uuid::parse_str(&niveau.get()).ok();
        async move {
            match n {
                Some(n) => session::client()
                    .eva10_harmonisation(periode, n)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Selection id="evp-niveau".to_string() libelle="Niveau".to_string() valeur=niveau options=options/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de l'harmonisation…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(h))) => view! { <TableHarmonisation h=h/> }.into_any(),
        }}
    }
}

#[component]
fn TableHarmonisation(h: HarmonisationDto) -> impl IntoView {
    if h.matieres.is_empty() {
        return view! { <EtatVide titre="Aucun résultat" message="Aucune matière notée pour ce niveau dans cette période."/> }.into_any();
    }
    view! {
        {avertissements(&h.avertissements)}
        <h3>{format!("Niveau {}", h.niveau_libelle)}</h3>
        {h.matieres.into_iter().map(|m| view! {
            <table class="ui-tableau evp-tableau">
                <caption>
                    {m.matiere_libelle.clone()}
                    " — moyenne du niveau "{moyenne(&m.niveau)}" ("{effectif(&m.niveau)}" élèves)"
                </caption>
                <thead>
                    <tr>
                        <th scope="col">"Classe"</th>
                        <th scope="col">"Élèves"</th>
                        <th scope="col">"Moyenne"</th>
                        <th scope="col">"Écart au niveau"</th>
                    </tr>
                </thead>
                <tbody>
                    {m.classes.into_iter().map(|c| view! {
                        <tr>
                            <th scope="row">{c.classe_libelle.clone()}</th>
                            <td>{effectif(&c.stats)}</td>
                            <td>{moyenne(&c.stats)}</td>
                            <td>{c.ecart_m.map_or("—".to_string(), ecart)}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
        }).collect_view()}
    }
    .into_any()
}

#[component]
fn NonPubliees() -> impl IntoView {
    let delai = RwSignal::new(String::new());
    let applique = RwSignal::new(None::<i64>);
    let erreur = RwSignal::new(None::<String>);
    let donnees = LocalResource::new(move || {
        let d = applique.get();
        async move { session::client().eva10_non_publiees(d).await }
    });
    let appliquer = move |_| match delai_non_publiees(&delai.get()) {
        Ok(d) => {
            erreur.set(None);
            applique.set(d);
        }
        Err(m) => erreur.set(Some(m)),
    };
    view! {
        <section class="classe-section" aria-labelledby="evp-nonpub">
            <h2 id="evp-nonpub">"Évaluations en attente de publication"</h2>
            <p class="texte-attenue">
                "Des faits, pas des reproches : une évaluation peut attendre sa correction. Les plus anciennes d'abord."
            </p>
            <div class="evp-ligne">
                <ChampTexte id="evp-delai".to_string() libelle="Délai en jours (vide : celui de l'établissement)".to_string()
                    valeur=delai genre="number" erreur=Signal::derive(move || erreur.get())/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(appliquer)>"Afficher"</Bouton>
            </div>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des évaluations non publiées…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <ListeNonPubliees d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeNonPubliees(d: NonPublieesDto) -> impl IntoView {
    if d.evaluations.is_empty() {
        return view! {
            <EtatVide titre="Rien en attente"
                message=format!("Aucune évaluation ouverte n'attend sa publication depuis plus de {} jour(s).", d.delai_jours)/>
        }
        .into_any();
    }
    view! {
        <p class="texte-attenue" role="status">
            {format!("{} évaluation(s) non publiée(s) depuis plus de {} jour(s), au {}.",
                d.evaluations.len(), d.delai_jours, date_complete(d.jour))}
        </p>
        <ul class="evp-liste">
            {d.evaluations.into_iter().map(|e| {
                let phrase = phrase_retard(e.jours, e.resultats_saisis, e.en_cours_de_correction, e.publication_programmee);
                let profs = match e.professeurs.len() {
                    0 => String::new(),
                    1 => " · 1 professeur".to_string(),
                    n => format!(" · {n} professeurs"),
                };
                view! {
                    <li class="evp-carte">
                        <p><strong>{e.titre.clone()}</strong>" — "{e.cours_libelle.clone()}</p>
                        <p>{format!("Évaluation du {}", date_longue(e.date_eval))}</p>
                        <p class="texte-attenue">{phrase}{profs}</p>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn Journal() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva10_consultations().await });
    view! {
        <section class="classe-section" aria-labelledby="evp-journal">
            <h2 id="evp-journal">"Journal des consultations"</h2>
            <p class="texte-attenue">"Qui a regardé quelles statistiques, et quand. Le journal ne garde aucune valeur."</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune consultation" message="Personne n'a encore consulté de statistiques."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <table class="ui-tableau evp-tableau">
                        <caption class="ui-sr">"Consultations de statistiques : date, vue, axe"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Le"</th>
                                <th scope="col">"Vue"</th>
                                <th scope="col">"Axe"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {l.into_iter().map(|c| view! {
                                <tr>
                                    <th scope="row">{date_heure_paris(c.le)}</th>
                                    <td>{libelle_vue_journal(&c.vue)}</td>
                                    <td>{c.axe.as_deref().map(libelle_axe).unwrap_or_default()}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}

// ═══════════════════════════════════ Évaluations communes ═══════════════════════════════════

#[component]
pub fn PageCommunes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let communes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().eva10_communes().await }
    });
    let moteur = use_droits_moteur();
    view! {
        <Title text="Évaluations communes"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Évaluations communes".to_string()
            sous_titre="Même sujet, même date, même barème pour plusieurs groupes : examen blanc, évaluation de niveau.".to_string()
        >
            <LienBouton href=format!("{RACINE}/charge") variante=Variante::Secondaire>"Charge d'une classe"</LienBouton>
        </EnTetePage>
        {move || moteur.get().a("periodes.verrouiller").then(|| view! { <CreerCommune version=version/> })}
        <section class="classe-section" aria-labelledby="evc-liste">
            <h2 id="evc-liste">"Les évaluations communes"</h2>
            {move || match communes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des évaluations communes…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| communes.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune évaluation commune" message="Aucune n'a encore été créée."/>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeCommunes l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeCommunes(l: Vec<CommuneDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">"Évaluations communes : nom, date, barème, groupes"</caption>
            <thead>
                <tr>
                    <th scope="col">"Évaluation"</th>
                    <th scope="col">"Date"</th>
                    <th scope="col">"Barème"</th>
                    <th scope="col">"Groupes"</th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|c| view! {
                    <tr>
                        <th scope="row">
                            <a href=lien_commune(c.id)>{c.libelle.clone()}</a>
                            {c.examen_blanc.then(|| view! { " "<Badge libelle="Examen blanc".to_string() ton=TonEtat::Info/> })}
                        </th>
                        <td>{date_longue(c.date_eval)}</td>
                        <td>{format!("sur {}", points(c.bareme_m))}</td>
                        <td>{c.evaluations.len()}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn CreerCommune(version: RwSignal<u32>) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let bareme = RwSignal::new("20".to_string());
    let examen = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let envoyer = move |_| {
        let saisie = SaisieCommune {
            libelle: libelle.get(),
            date: date.get(),
            bareme: bareme.get(),
            examen_blanc: examen.get(),
        };
        let corps = match corps_commune(&saisie) {
            Ok(c) => c,
            Err(m) => {
                ecriture.erreur.set(Some(m));
                return;
            }
        };
        ecriture.lancer(async move {
            session::client()
                .eva10_creer_commune(&corps)
                .await
                .map(|c| {
                    libelle.set(String::new());
                    format!("Évaluation commune « {} » créée.", c.libelle)
                })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section" aria-labelledby="evc-creer">
            <h2 id="evc-creer">"Créer une évaluation commune"</h2>
            <p class="texte-attenue">
                "Les professeurs créent chacun leur évaluation ; la direction les rattache ensuite. Le serveur refuse une date ou un barème différents, et deux évaluations d'un même cours."
            </p>
            <ChampTexte id="evc-libelle".to_string() libelle="Nom".to_string() valeur=libelle requis=true
                placeholder="Bac blanc de français".to_string()/>
            <div class="evp-ligne">
                <ChampTexte id="evc-date".to_string() libelle="Date".to_string() valeur=date genre="date" requis=true/>
                <ChampTexte id="evc-bareme".to_string() libelle="Barème (points)".to_string() valeur=bareme inputmode="decimal".to_string()/>
            </div>
            <Case id="evc-examen".to_string() libelle="Examen blanc (permet de comparer au contrôle continu)".to_string() coche=examen/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(envoyer)>"Créer"</Bouton>
        </section>
    }
}

#[component]
pub fn PageCommune() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let commune = LocalResource::new(move || {
        let _ = version.get();
        async move {
            match id() {
                Some(i) => session::client().eva10_commune(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Évaluation commune"/>
        {move || match commune.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'évaluation commune…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Évaluation commune introuvable" message="Elle n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href=format!("{RACINE}/communes") variante=Variante::Secondaire>"Retour à la liste"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| commune.refetch())/>
            }.into_any(),
            Some(Ok(c)) => view! { <FicheCommune c=c version=version/> }.into_any(),
        }}
    }
}

#[component]
fn FicheCommune(c: CommuneDto, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let id = c.id;
    let direction = move || moteur.get().a("periodes.verrouiller");
    let examen = c.examen_blanc;
    view! {
        <EnTetePage
            surtitre="Évaluation commune".to_string()
            titre=c.libelle.clone()
            sous_titre=format!("{} · sur {}", date_longue(c.date_eval), points(c.bareme_m))
        >
            <LienBouton href=format!("{RACINE}/communes") variante=Variante::Secondaire>"Retour"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section" aria-labelledby="evc-evals">
            <h2 id="evc-evals">"Évaluations rattachées"</h2>
            {if c.evaluations.is_empty() {
                view! { <p class="texte-attenue">"Aucune évaluation rattachée pour l'instant."</p> }.into_any()
            } else {
                view! {
                    <ul class="evp-liste">
                        {c.evaluations.into_iter().map(|e| {
                            let eid = e.evaluation_id;
                            let etiquette = format!("Détacher {} ({})", e.titre, e.cours_libelle);
                            view! {
                                <li class="evp-carte">
                                    <p>
                                        <strong>{e.cours_libelle.clone()}</strong>" — "{e.titre.clone()}
                                        " "
                                        <Badge libelle=if e.publiee { "Publiée" } else { "Non publiée" }.to_string()
                                            ton=if e.publiee { TonEtat::Ok } else { TonEtat::Neutre }/>
                                        {e.mon_cours.then(|| view! { " "<Badge libelle="Mon cours".to_string() ton=TonEtat::Info/> })}
                                    </p>
                                    {move || direction().then(|| {
                                        let etiquette = etiquette.clone();
                                        view! {
                                            <Bouton variante=Variante::Discret libelle_accessible=etiquette
                                                en_cours=Signal::derive(move || ecriture.en_cours.get())
                                                on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().eva10_detacher(id, vec![eid]).await
                                                            .map(|_| "Évaluation détachée.".to_string())
                                                    });
                                                })>"Détacher"</Bouton>
                                        }
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        {move || direction().then(|| view! { <Rattachement id=id version=version ecriture=ecriture/> })}
        <Comparaison id=id version=version/>
        {move || (examen && direction()).then(|| view! { <Ecarts id=id version=version/> })}
    }
}

/// Direction : les évaluations que les professeurs ont créées et qui peuvent rejoindre celle-ci.
#[component]
fn Rattachement(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let candidates = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva10_candidates(id).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="evc-ajout">
            <h2 id="evc-ajout">"Rattacher des évaluations"</h2>
            {move || match candidates.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des évaluations possibles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidates.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">{MENTION_AUCUNE_CANDIDATE}</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="evp-liste">
                        {l.into_iter().map(|e| {
                            let eid = e.evaluation_id;
                            let etiquette = format!("Rattacher {} ({})", e.titre, e.cours_libelle);
                            view! {
                                <li class="evp-carte">
                                    <p><strong>{e.cours_libelle.clone()}</strong>" — "{e.titre.clone()}</p>
                                    <Bouton variante=Variante::Secondaire libelle_accessible=etiquette
                                        en_cours=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().eva10_rattacher(id, vec![eid]).await
                                                    .map(|_| "Évaluation rattachée.".to_string())
                                            });
                                        })>"Rattacher"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

const MENTION_AUCUNE_CANDIDATE: &str = "Aucune évaluation à rattacher. Les professeurs doivent avoir créé une évaluation notée à la même date et sur le même barème, une seule par cours.";

#[component]
fn Comparaison(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva10_comparaison(id).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="evc-comp">
            <h2 id="evc-comp">"Comparaison entre groupes"</h2>
            <p class="texte-attenue">{MENTION_JOURNAL}</p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la comparaison…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <TableComparaison d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableComparaison(d: ComparaisonCommuneDto) -> impl IntoView {
    let professeur = d.vue == "professeur";
    view! {
        {avertissements(&d.avertissements)}
        {professeur.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Vous voyez vos groupes ; les autres sont résumés sans détail".to_string()/>
        })}
        {d.ensemble.as_ref().map(|s| view! {
            <p><strong>"Ensemble de l'évaluation : "</strong>
                {format!("{} élèves, moyenne {}, médiane {}", s.effectif, points(s.moyenne_m), points(s.mediane_m))}</p>
        })}
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">"Comparaison entre groupes : élèves, moyenne, médiane, extrêmes, résultats non comptés"</caption>
            <thead>
                <tr>
                    <th scope="col">"Groupe"</th>
                    <th scope="col">"Élèves"</th>
                    <th scope="col">"Moyenne"</th>
                    <th scope="col">"Médiane"</th>
                    <th scope="col">"Plus bas à plus haut"</th>
                    <th scope="col">"Non comptés"</th>
                </tr>
            </thead>
            <tbody>
                {d.groupes.into_iter().map(|g| view! {
                    <tr>
                        <th scope="row">{g.cours_libelle.clone()}</th>
                        <td>{effectif(&g.stats)}</td>
                        <td>{moyenne(&g.stats)}</td>
                        <td>{mediane(&g.stats)}</td>
                        <td>{extremes(&g.stats)}</td>
                        <td>{g.non_comptes}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        {d.autres_groupes.map(|a| view! {
            <p class="texte-attenue">
                {match (a.moyenne_m, a.effectif) {
                    (Some(m), Some(e)) => format!(
                        "{} autre(s) groupe(s) : moyenne anonyme {} sur {} élèves.", a.groupes, points(m), e),
                    _ => format!(
                        "{} autre(s) groupe(s). Leur moyenne n'est pas affichée : trop peu de groupes ou d'élèves pour rester anonyme, ou résultats non publiés.",
                        a.groupes),
                }}
            </p>
        })}
    }
}

#[component]
fn Ecarts(id: Uuid, version: RwSignal<u32>) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva10_ecarts_examen(id).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="evc-ecarts">
            <h2 id="evc-ecarts">"Examen blanc et contrôle continu"</h2>
            <p class="texte-attenue">
                "Pour chaque élève noté à l'examen, sa note est comparée à sa moyenne de contrôle continu dans le cours, examen exclu."
            </p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des écarts…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <TableEcarts d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableEcarts(d: EcartsExamenDto) -> impl IntoView {
    let mut lignes = d.groupes;
    lignes.push(d.ensemble);
    view! {
        {avertissements(&d.avertissements)}
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">"Écarts examen blanc et contrôle continu : élèves, moyennes, écart"</caption>
            <thead>
                <tr>
                    <th scope="col">"Groupe"</th>
                    <th scope="col">"Élèves"</th>
                    <th scope="col">"Examen"</th>
                    <th scope="col">"Contrôle continu"</th>
                    <th scope="col">"Écart"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|g| {
                    let phrase = phrase_ecart(g.ecart_m);
                    view! {
                        <tr>
                            <th scope="row">{g.cours_libelle.clone()}</th>
                            <td>{g.effectif}</td>
                            <td>{g.moyenne_examen_m.map_or("—".to_string(), points)}</td>
                            <td>{g.moyenne_controle_continu_m.map_or("—".to_string(), points)}</td>
                            <td>
                                <span aria-hidden="true">{g.ecart_m.map_or("—".to_string(), ecart)}</span>
                                <span class="ui-sr">{phrase}</span>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ Charge d'évaluations ═══════════════════════════════════

#[component]
pub fn PageCharge() -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    view! {
        <Title text="Charge d'évaluations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Charge d'évaluations d'une classe".to_string()
            sous_titre="Combien d'évaluations par semaine, et les jours où la classe en a deux ou plus. Aucune note n'apparaît.".to_string()
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe" message="Aucune classe n'est visible pour vous."/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une classe…".to_string()))
                    .chain(l.into_iter().map(|c| (c.id.to_string(), c.libelle)))
                    .collect();
                view! { <ChargeClasse options=options/> }.into_any()
            }
        }}
    }
}

#[component]
fn ChargeClasse(options: Vec<(String, String)>) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let fenetre = RwSignal::new(None::<(chrono::NaiveDate, chrono::NaiveDate)>);
    let erreur = RwSignal::new(None::<String>);
    // Les dates du jour sont posées après l'hydratation, jamais dans le HTML du serveur.
    Effect::new(move |_| {
        if du.get_untracked().is_empty() {
            let (d, a) = fenetre_par_defaut(aujourdhui());
            du.set(d.to_string());
            au.set(a.to_string());
            fenetre.set(Some((d, a)));
        }
    });
    let afficher = move |_| match fenetre_charge(&du.get(), &au.get()) {
        Ok(f) => {
            erreur.set(None);
            fenetre.set(Some(f));
        }
        Err(m) => erreur.set(Some(m)),
    };
    let donnees = LocalResource::new(move || {
        let c = Uuid::parse_str(&classe.get()).ok();
        let f = fenetre.get();
        async move {
            match (c, f) {
                (Some(c), Some((d, a))) => session::client().eva10_charge(c, d, a).await.map(Some),
                _ => Ok(None),
            }
        }
    });
    view! {
        <Selection id="evch-classe".to_string() libelle="Classe".to_string() valeur=classe options=options/>
        <div class="evp-ligne">
            <ChampTexte id="evch-du".to_string() libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="evch-au".to_string() libelle="Au".to_string() valeur=au genre="date"
                erreur=Signal::derive(move || erreur.get())/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(afficher)>"Afficher"</Bouton>
        </div>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la charge…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(c))) => view! { <TableCharge c=c/> }.into_any(),
        }}
    }
}

#[component]
fn TableCharge(c: ChargeClasseDto) -> impl IntoView {
    if c.evaluations.is_empty() {
        return view! { <EtatVide titre="Aucune évaluation" message="Aucune évaluation n'est prévue sur cette période."/> }.into_any();
    }
    view! {
        <table class="ui-tableau evp-tableau">
            <caption class="ui-sr">"Charge par semaine : semaine, évaluations, jours chargés"</caption>
            <thead>
                <tr>
                    <th scope="col">"Semaine du"</th>
                    <th scope="col">"Évaluations"</th>
                    <th scope="col">"Jours avec deux évaluations ou plus"</th>
                </tr>
            </thead>
            <tbody>
                {c.semaines.into_iter().map(|s| {
                    let jours = if s.jours_charges.is_empty() {
                        "—".to_string()
                    } else {
                        s.jours_charges.iter().map(|j| date_longue(*j)).collect::<Vec<_>>().join(", ")
                    };
                    let charge = !s.jours_charges.is_empty();
                    view! {
                        <tr>
                            <th scope="row">{date_longue(s.lundi)}</th>
                            <td>{s.evaluations}</td>
                            <td>{charge.then(|| view! { <Badge libelle="Chargée".to_string() ton=TonEtat::Avertissement/> " " })}{jours}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        <h3>"Les évaluations"</h3>
        <ul class="evp-liste">
            {c.evaluations.into_iter().map(|e| view! {
                <li class="evp-carte">
                    <p>
                        <strong>{date_longue(e.date_eval)}</strong>" — "{e.cours_libelle.clone()}" — "{e.titre.clone()}
                        {e.commune.then(|| view! { " "<Badge libelle="Commune".to_string() ton=TonEtat::Info/> })}
                        {(!e.annoncee).then(|| view! { " "<Badge libelle="Non annoncée".to_string()/> })}
                    </p>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}
