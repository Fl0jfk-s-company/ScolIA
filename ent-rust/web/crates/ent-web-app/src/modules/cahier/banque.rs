//! **Banque d'exercices** (`/web/cahier/banque`, lot C10, côté professeur) : créer, modifier (une version nouvelle si
//! l'exercice est figé), copier, archiver, rectifier un corrigé faux, joindre à un travail et lire les statistiques.
//! Le serveur décide de tout (droits, figement, partage à la discipline). Un score reste une proposition (R-C20).

use ent_web_api::cahier_c10_types::{
    ExerciceBody, ExerciceDto, ExerciceResumeDto, JoindreBody, StatistiquesDto, MODES_CORRECTION,
};
use ent_web_api::{ApiError, MatiereCatalogue};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_banque::*;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_BANQUE: &str = "/web/cahier/banque";

#[component]
pub fn PageBanque() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Banque d'exercices"/>
        <EnTetePage
            surtitre="Cahier de textes".to_string()
            titre="Banque d'exercices".to_string()
            sous_titre="Exercices à correction automatique, à joindre à un travail.".to_string()
        />
        {move || if droits.get().cahier_ecrire {
            view! { <Banque/> }.into_any()
        } else {
            view! { <AccesRefuse message="La banque d'exercices est réservée aux enseignants."/> }.into_any()
        }}
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Edition {
    Aucune,
    Nouveau,
    Existant(Uuid),
}

#[component]
fn Banque() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().c10_banque().await }
    });
    let matieres = LocalResource::new(|| async { session::client().matieres_catalogue().await });
    let edition = RwSignal::new(Edition::Aucune);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Bouton on_click=Callback::new(move |_| edition.set(Edition::Nouveau))>"Nouvel exercice"</Bouton>
        <RetourEcriture ecriture=ecriture/>
        {move || match edition.get() {
            Edition::Aucune => ().into_any(),
            e => {
                let m = matieres.get().and_then(Result::ok).unwrap_or_default();
                let id = match e { Edition::Existant(id) => Some(id), _ => None };
                view! { <Editeur id=id matieres=m edition=edition version=version/> }.into_any()
            }
        }}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la banque…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(b)) if b.mes.is_empty() && b.discipline.is_empty() =>
                view! { <EtatVide titre="Aucun exercice" message="Créez votre premier exercice."/> }.into_any(),
            Some(Ok(b)) => view! {
                <Groupe titre="Mes exercices" exercices=b.mes edition=edition ecriture=ecriture/>
                <Groupe titre="Partagés dans ma discipline" exercices=b.discipline edition=edition ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn Groupe(
    titre: &'static str,
    exercices: Vec<ExerciceResumeDto>,
    edition: RwSignal<Edition>,
    ecriture: Ecriture,
) -> impl IntoView {
    if exercices.is_empty() {
        return ().into_any();
    }
    view! {
        <h2>{titre}</h2>
        <ul>
            {exercices.into_iter().map(|x| {
                let id = x.id;
                let mien = x.mien;
                let confirmer = RwSignal::new(false);
                let detail = format!(
                    " — {} question(s), {} point(s), version {}{}",
                    x.nb_questions,
                    x.bareme,
                    x.version,
                    if mien { String::new() } else { format!(", par {}", x.auteur) },
                );
                view! {
                    <li>
                        <strong>{x.titre.clone()}</strong>{detail}" "
                        {x.fige.then(|| view! { <Badge libelle="Déjà joint".to_string() ton=TonEtat::Info/> })}
                        {mien.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Modifier {}", x.titre) on_click=Callback::new(move |_| edition.set(Edition::Existant(id)))>"Modifier"</Bouton>
                        })}
                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Copier {}", x.titre) en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().c10_copier(id).await?;
                                Ok("Exercice copié dans votre banque.".to_string())
                            });
                        })>"Copier"</Bouton>
                        {mien.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Archiver {}", x.titre) en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Archiver"</Bouton>
                            <Confirmation
                                ouvert=confirmer
                                id=format!("bq-archiver-{id}")
                                titre="Archiver cet exercice ?"
                                message="Il quitte définitivement la banque ; les travaux qui l'utilisent le gardent."
                                libelle_confirmer="Archiver"
                                on_confirmer=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().c10_archiver(id).await?;
                                        Ok("Exercice archivé.".to_string())
                                    });
                                })
                            />
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// Une question en cours de saisie (signaux indépendants, identifiant local pour la liste).
#[derive(Clone, Copy)]
struct Ligne {
    cle: usize,
    type_question: RwSignal<String>,
    enonce: RwSignal<String>,
    points: RwSignal<String>,
    reponses: RwSignal<String>,
    vrai: RwSignal<String>,
    tolerance: RwSignal<String>,
    explication: RwSignal<String>,
    facultative: RwSignal<bool>,
    casse: RwSignal<bool>,
    accents: RwSignal<bool>,
}

impl Ligne {
    fn nouvelle(cle: usize, s: SaisieQuestion) -> Self {
        Self {
            cle,
            type_question: RwSignal::new(s.type_question),
            enonce: RwSignal::new(s.enonce),
            points: RwSignal::new(s.points),
            reponses: RwSignal::new(s.reponses),
            vrai: RwSignal::new(s.vrai),
            tolerance: RwSignal::new(s.tolerance),
            explication: RwSignal::new(s.explication),
            facultative: RwSignal::new(s.facultative),
            casse: RwSignal::new(s.casse),
            accents: RwSignal::new(s.accents),
        }
    }
    fn saisie(&self) -> SaisieQuestion {
        SaisieQuestion {
            type_question: self.type_question.get_untracked(),
            enonce: self.enonce.get_untracked(),
            points: self.points.get_untracked(),
            reponses: self.reponses.get_untracked(),
            vrai: self.vrai.get_untracked(),
            tolerance: self.tolerance.get_untracked(),
            explication: self.explication.get_untracked(),
            facultative: self.facultative.get_untracked(),
            casse: self.casse.get_untracked(),
            accents: self.accents.get_untracked(),
        }
    }
}

#[component]
fn Editeur(
    id: Option<Uuid>,
    matieres: Vec<MatiereCatalogue>,
    edition: RwSignal<Edition>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let original = LocalResource::new(move || async move {
        match id {
            Some(id) => session::client().c10_lire(id).await.map(Some),
            None => Ok(None),
        }
    });
    let matieres = StoredValue::new(matieres);
    view! {
        {move || match original.get() {
            None => view! { <Squelette lignes=4 libelle="Ouverture de l'exercice…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| original.refetch())/> }.into_any(),
            Some(Ok(o)) => view! { <Formulaire original=o matieres=matieres.get_value() edition=edition version=version/> }.into_any(),
        }}
    }
}

fn libelle_correction(m: &str) -> &'static str {
    match m {
        "question" => "Après chaque question",
        "remise" => "Après la remise",
        "echeance" => "Après l'échéance",
        "jamais" => "Jamais",
        _ => "Autre",
    }
}

#[component]
fn Formulaire(
    original: Option<ExerciceDto>,
    matieres: Vec<MatiereCatalogue>,
    edition: RwSignal<Edition>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let o = original.as_ref();
    let titre = RwSignal::new(o.map(|x| x.resume.titre.clone()).unwrap_or_default());
    let consigne = RwSignal::new(o.map(|x| x.consigne.clone()).unwrap_or_default());
    let matiere = RwSignal::new(
        o.and_then(|x| x.resume.matiere_id)
            .map(|m| m.to_string())
            .unwrap_or_default(),
    );
    let partage = RwSignal::new(o.is_some_and(|x| x.resume.partage == "discipline"));
    let tentatives = RwSignal::new(o.map_or(1, |x| x.tentatives_max).to_string());
    let melange = RwSignal::new(o.is_some_and(|x| x.melange));
    let correction = RwSignal::new(o.map_or("remise".to_string(), |x| x.correction.clone()));
    let duree = RwSignal::new(
        o.and_then(|x| x.duree_limite_min)
            .map(|d| d.to_string())
            .unwrap_or_default(),
    );
    let initiales: Vec<SaisieQuestion> = match o {
        Some(x) => {
            let mut q = x.questions.clone();
            q.sort_by_key(|q| q.ordre);
            q.iter().map(saisie_de).collect()
        }
        None => vec![question_vide()],
    };
    let suivante = RwSignal::new(initiales.len());
    let lignes = RwSignal::new(
        initiales
            .into_iter()
            .enumerate()
            .map(|(i, s)| Ligne::nouvelle(i, s))
            .collect::<Vec<_>>(),
    );
    let erreur = RwSignal::new(None::<String>);
    let motif = RwSignal::new(String::new());
    let original = StoredValue::new(original);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
    }));
    let options_matieres: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucune".to_string()))
            .chain(
                matieres
                    .iter()
                    .map(|m| (m.id.to_string(), m.libelle.clone())),
            )
            .collect();
    let options_correction: Vec<(String, String)> = MODES_CORRECTION
        .iter()
        .map(|m| (m.to_string(), libelle_correction(m).to_string()))
        .collect();
    let preparer = move || -> Result<ExerciceBody, String> {
        if titre.get_untracked().trim().is_empty() {
            return Err("Donnez un titre.".to_string());
        }
        let essais: i16 = tentatives
            .get_untracked()
            .trim()
            .parse()
            .map_err(|_| "Nombre de tentatives : un nombre entier.".to_string())?;
        let texte_duree = duree.get_untracked();
        let duree_min = match texte_duree.trim() {
            "" => None,
            t => Some(
                t.parse::<i16>()
                    .map_err(|_| "Durée : un nombre de minutes.".to_string())?,
            ),
        };
        let matiere_id = Uuid::parse_str(&matiere.get_untracked()).ok();
        if partage.get_untracked() && matiere_id.is_none() {
            return Err("Pour partager à la discipline, choisissez la matière.".to_string());
        }
        let questions = lignes
            .get_untracked()
            .iter()
            .enumerate()
            .map(|(i, l)| corps_question(&l.saisie(), i + 1))
            .collect::<Result<Vec<_>, _>>()?;
        if questions.is_empty() {
            return Err("Ajoutez au moins une question.".to_string());
        }
        Ok(ExerciceBody {
            titre: titre.get_untracked().trim().to_string(),
            consigne: consigne.get_untracked().trim().to_string(),
            matiere_id,
            partage: if partage.get_untracked() {
                "discipline"
            } else {
                "prive"
            }
            .to_string(),
            tentatives_max: essais,
            melange: melange.get_untracked(),
            correction: correction.get_untracked(),
            duree_limite_min: duree_min,
            questions,
        })
    };
    let enregistrer = move |_| match preparer() {
        Err(m) => erreur.set(Some(m)),
        Ok(b) => {
            erreur.set(None);
            let existant = original.with_value(|o| o.as_ref().map(|x| x.resume.id));
            ecriture.lancer(async move {
                let x = match existant {
                    Some(id) => session::client().c10_modifier(id, &b).await?,
                    None => session::client().c10_creer(&b).await?,
                };
                edition.set(Edition::Aucune);
                Ok(if x.nouvelle_version {
                    "Nouvelle version enregistrée ; l'ancienne reste sur les travaux déjà donnés."
                        .to_string()
                } else {
                    "Exercice enregistré.".to_string()
                })
            });
        }
    };
    let rectifier = move |_| {
        let saisies: Vec<SaisieQuestion> =
            lignes.get_untracked().iter().map(Ligne::saisie).collect();
        let Some(o) = original.get_value() else {
            return;
        };
        match corps_correction(&motif.get_untracked(), &o, &saisies) {
            Err(m) => erreur.set(Some(m)),
            Ok(b) => {
                erreur.set(None);
                let id = o.resume.id;
                ecriture.lancer(async move {
                    let r = session::client().c10_corriger(id, &b).await?;
                    // L'original affiché n'est plus le bon : une seconde rectification repart d'une lecture fraîche.
                    edition.set(Edition::Aucune);
                    Ok(format!(
                        "Corrigé rectifié : {} tentative(s) recalculée(s), {} score(s) modifié(s).",
                        r.tentatives_recalculees, r.scores_changes
                    ))
                });
            }
        }
    };
    let fige = original.with_value(|o| o.as_ref().is_some_and(|x| x.resume.fige));
    view! {
        <section class="classe-section" aria-labelledby="bq-edition">
            <h2 id="bq-edition">{if original.with_value(Option::is_some) { "Modifier l'exercice" } else { "Nouvel exercice" }}</h2>
            <ChampTexte id="bq-titre".to_string() libelle="Titre".to_string() valeur=titre/>
            <ZoneTexte id="bq-consigne".to_string() libelle="Consigne (facultatif)".to_string() valeur=consigne/>
            <Selection id="bq-matiere".to_string() libelle="Matière".to_string() valeur=matiere options=options_matieres/>
            <Case id="bq-partage" libelle="Partager dans ma discipline" coche=partage/>
            <ChampTexte id="bq-essais".to_string() libelle="Tentatives permises".to_string() valeur=tentatives inputmode="numeric".to_string()/>
            <ChampTexte id="bq-duree".to_string() libelle="Temps limité en minutes (facultatif)".to_string() valeur=duree inputmode="numeric".to_string()/>
            <Selection id="bq-correction".to_string() libelle="Correction montrée à l'élève".to_string() valeur=correction options=options_correction/>
            <Case id="bq-melange" libelle="Mélanger les questions et les choix" coche=melange/>
            <For each=move || lignes.get() key=|l| l.cle children=move |l| {
                let n = move || lignes.with(|v| v.iter().position(|x| x.cle == l.cle).unwrap_or(0) + 1);
                view! {
                    <fieldset>
                        <legend>{move || format!("Question {}", n())}</legend>
                        <Selection id=format!("bq-type-{}", l.cle) libelle="Type".to_string() valeur=l.type_question options=options_types()/>
                        <ZoneTexte id=format!("bq-enonce-{}", l.cle) libelle="Énoncé".to_string() valeur=l.enonce/>
                        <p class="texte-attenue">{move || aide_saisie(&l.type_question.get())}</p>
                        {move || if l.type_question.get() == "vrai_faux" {
                            view! { <Selection id=format!("bq-vrai-{}", l.cle) libelle="Bonne réponse".to_string() valeur=l.vrai options=vec![("vrai".into(), "Vrai".into()), ("faux".into(), "Faux".into())]/> }.into_any()
                        } else {
                            view! { <ZoneTexte id=format!("bq-reponses-{}", l.cle) libelle="Réponses".to_string() valeur=l.reponses/> }.into_any()
                        }}
                        {move || (l.type_question.get() == "numerique").then(|| view! {
                            <ChampTexte id=format!("bq-tol-{}", l.cle) libelle="Écart toléré (facultatif)".to_string() valeur=l.tolerance inputmode="decimal".to_string()/>
                        })}
                        {move || texte_saisi(&l.type_question.get()).then(|| view! {
                            <Case id=format!("bq-casse-{}", l.cle) libelle="Les majuscules comptent" coche=l.casse/>
                            <Case id=format!("bq-accents-{}", l.cle) libelle="Les accents comptent" coche=l.accents/>
                        })}
                        <ChampTexte id=format!("bq-points-{}", l.cle) libelle="Points".to_string() valeur=l.points inputmode="decimal".to_string()/>
                        <ChampTexte id=format!("bq-expl-{}", l.cle) libelle="Explication (facultatif)".to_string() valeur=l.explication/>
                        <Case id=format!("bq-fac-{}", l.cle) libelle="Question facultative" coche=l.facultative/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lignes.update(|v| v.retain(|x| x.cle != l.cle)))>"Retirer cette question"</Bouton>
                    </fieldset>
                }
            }/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let cle = suivante.get_untracked();
                suivante.set(cle + 1);
                lignes.update(|v| v.push(Ligne::nouvelle(cle, question_vide())));
            })>"Ajouter une question"</Bouton>
            {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            <RetourEcriture ecriture=ecriture/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| edition.set(Edition::Aucune))>"Fermer"</Bouton>
            {fige.then(|| view! {
                <details>
                    <summary>"Un corrigé est faux : rectifier sans nouvelle version"</summary>
                    <p class="texte-attenue">"Corrigez les réponses ci-dessus (sans changer les énoncés), puis indiquez pourquoi. Les scores proposés sont recalculés."</p>
                    <ChampTexte id="bq-motif".to_string() libelle="Motif".to_string() valeur=motif/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(rectifier)>"Rectifier le corrigé"</Bouton>
                </details>
            })}
        </section>
    }
}

// ───────────────────────────── exercices d'un travail ─────────────────────────────

/// Sur la page d'un travail : joindre des exercices de la banque et lire les statistiques.
#[component]
pub fn ExercicesDuTravail(travail: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async move {
            let c = session::client();
            let joints = c.c10_joints(travail).await?;
            let banque = c.c10_banque().await?;
            Ok::<_, ApiError>((joints, banque))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let choix = RwSignal::new(String::new());
    let stats = RwSignal::new(None::<StatistiquesDto>);
    let erreur_stats = RwSignal::new(None::<String>);
    view! {
        <section class="classe-section" aria-labelledby="bq-travail">
            <h2 id="bq-travail">"Exercices en ligne"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des exercices…"/> }.into_any(),
                // Qui suit les copies sans intervenir dans le cours (direction) ne règle pas ses exercices.
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => view! {
                    <p class="texte-attenue">"Réservés aux enseignants du cours."</p>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((joints, banque))) => {
                    let ids: Vec<Uuid> = joints.iter().map(|j| j.exercice_id).collect();
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un exercice…".to_string()))
                        .chain(banque.mes.iter().filter(|x| !ids.contains(&x.id)).map(|x| (x.id.to_string(), x.titre.clone())))
                        .collect();
                    let ids = StoredValue::new(ids);
                    let joindre = move |_| {
                        let Ok(nouveau) = Uuid::parse_str(&choix.get_untracked()) else { return };
                        let mut liste = ids.get_value();
                        liste.push(nouveau);
                        ecriture.lancer(async move {
                            session::client().c10_joindre(travail, &JoindreBody { exercice_ids: liste }).await?;
                            choix.set(String::new());
                            Ok("Exercice joint au travail.".to_string())
                        });
                    };
                    view! {
                        <ul>
                            {joints.into_iter().map(|j| {
                                let exercice = j.exercice_id;
                                let retirable = j.nb_tentatives == 0;
                                view! {
                                    <li>
                                        {format!("{} (version {}) — {} tentative(s)", j.titre, j.version, j.nb_tentatives)}" "
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            erreur_stats.set(None);
                                            spawn_local(async move {
                                                match session::client().c10_statistiques(travail, exercice).await {
                                                    Ok(s) => stats.set(Some(s)),
                                                    Err(e) => erreur_stats.set(Some(message_echec(e))),
                                                }
                                            });
                                        })>"Résultats"</Bouton>
                                        {retirable.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                let liste: Vec<Uuid> = ids.get_value().into_iter().filter(|x| *x != exercice).collect();
                                                ecriture.lancer(async move {
                                                    session::client().c10_joindre(travail, &JoindreBody { exercice_ids: liste }).await?;
                                                    Ok("Exercice retiré du travail.".to_string())
                                                });
                                            })>"Retirer"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <Selection id="bq-joindre".to_string() libelle="Ajouter un exercice".to_string() valeur=choix options=options/>
                        <p class="texte-attenue">"Vos exercices seulement : copiez d'abord celui d'un collègue depuis la banque."</p>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(joindre)>"Joindre"</Bouton>
                        <p><LienBouton href=ADRESSE_BANQUE variante=Variante::Secondaire>"Ouvrir la banque d'exercices"</LienBouton></p>
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
            {move || erreur_stats.get().map(|m| view! { <p role="alert">{m}</p> })}
            {move || stats.get().map(|s| view! { <Statistiques s=s/> })}
        </section>
    }
}

#[component]
fn Statistiques(s: StatistiquesDto) -> impl IntoView {
    let resume = format!(
        "{} tentative(s) terminée(s), score moyen {}",
        s.tentatives_terminees,
        s.score_moyen
            .map(|m| format!("{m:.2} sur {}", s.bareme).replace('.', ","))
            .unwrap_or_else(|| "non disponible".to_string()),
    );
    view! {
        <p>{resume}</p>
        <table class="ui-tableau">
            <caption class="ui-sr">"Réussite par question"</caption>
            <thead><tr><th scope="col">"Question"</th><th scope="col">"Réussite"</th><th scope="col">"Réponses fréquentes"</th></tr></thead>
            <tbody>
                {s.questions.into_iter().map(|q| view! {
                    <tr>
                        <th scope="row">{q.enonce}</th>
                        <td>{q.taux_reussite.map(|t| format!("{t:.0} %")).unwrap_or_else(|| "—".to_string())}</td>
                        <td>{q.frequentes.iter().map(|f| format!("{} ({})", f.reponse, f.nombre)).collect::<Vec<_>>().join(", ")}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        <table class="ui-tableau">
            <caption class="ui-sr">"Résultat par élève"</caption>
            <thead><tr><th scope="col">"Élève"</th><th scope="col">"Tentatives"</th><th scope="col">"Meilleur score"</th></tr></thead>
            <tbody>
                {s.eleves.into_iter().map(|e| view! {
                    <tr>
                        <th scope="row">{format!("{} {}", e.prenom, e.nom)}</th>
                        <td>{if e.en_cours { format!("{} (en cours)", e.tentatives) } else { e.tentatives.to_string() }}</td>
                        <td>{e.meilleur_score.map(|m| m.to_string().replace('.', ",")).unwrap_or_else(|| "—".to_string())}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}
