//! **Barème détaillé** (socle 21, lot V3f ; `21_EVALUATIONS.md`, EVA-262 à EVA-264, CE-39, CE-83).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Exercices d'une évaluation, réussite par exercice, détail des points par élève, visibilité pour l'élève, conversion de la note | `/web/evaluations/bareme-detaille` | professeur propriétaire de l'évaluation |
//!
//! Règles d'écran : **la note est la somme des points** (le moteur la lit, l'écran ne la calcule que pour l'afficher
//! à côté pendant la saisie) ; un détail « périmé » est dit ; la réussite par exercice ne nomme personne et ne classe
//! personne ; une conversion **n'écrit rien sans aperçu**, l'empreinte de l'aperçu est renvoyée à la confirmation et
//! toute modification de la demande invalide l'aperçu ; seules les lignes modifiées partent ; aucune page n'est
//! bloquée côté client sur l'absence d'un droit (le serveur répond 403).

pub mod modele;

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v3::EvaluationColonneDto;
use ent_types::evaluations_v3f::{
    ApercuConversionDto, BaremeDetailleDto, ConversionBody, DetailsEvaluationDto, DupliquerBody,
    DupliquerItemDto, ExerciceDto, VisibiliteDetailBody,
};
use ent_web_api::{ApiError, EnseignementApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};
use modele::{
    corps_application, corps_bareme, corps_conversion, detaillable, libelle_source,
    lignes_a_envoyer, phrase_apercu, phrase_bareme, phrase_reussite, points_texte, textes_initiaux,
    total_saisi,
};

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.last())
        .map(|p| p.id.to_string())
        .unwrap_or_default()
}

#[component]
pub fn PageBaremeDetaille() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let enseignements = client.mes_enseignements(aujourdhui()).await?;
        // La grille des notes (`/eva/grille`) désigne une période de l'année : un identifiant de période de notes répond 404.
        let periodes = client.periodes_notes_annee().await?;
        Ok::<_, ApiError>((enseignements, periodes))
    });
    view! {
        <Title text="Barème détaillé"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Barème détaillé".to_string()
            sous_titre="Découper une évaluation en exercices, saisir les points par exercice, voir la réussite de la classe.".to_string()
        />
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enseignements…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((e, _))) if e.iter().all(|x| x.cours_id.is_none()) => view! {
                <EtatVide titre="Aucun enseignement" message="Aucun cours ne vous est rattaché."/>
            }.into_any(),
            Some(Ok((_, p))) if p.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok((e, p))) => view! { <ChoixEvaluation enseignements=e periodes=p/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixEvaluation(
    enseignements: Vec<EnseignementApi>,
    periodes: Vec<PeriodeNotesDto>,
) -> impl IntoView {
    let cours = RwSignal::new(String::new());
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let evaluation = RwSignal::new(String::new());
    let options_cours: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un cours…".to_string()))
            .chain(
                enseignements
                    .iter()
                    .filter_map(|e| e.cours_id.map(|c| (c.to_string(), e.libelle.clone()))),
            )
            .collect();
    let options_p: Vec<(String, String)> = periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect();
    let grille = LocalResource::new(move || {
        let c = Uuid::parse_str(&cours.get()).ok();
        let p = Uuid::parse_str(&periode.get()).ok();
        async move {
            match (c, p) {
                (Some(c), Some(p)) => session::client()
                    .eva3_grille(c, p)
                    .await
                    .map(|g| g.evaluations),
                _ => Ok(Vec::<EvaluationColonneDto>::new()),
            }
        }
    });
    let cibles: Vec<(String, String)> = options_cours.clone();
    view! {
        <div class="evb-ligne">
            <Selection id="evb-cours".to_string() libelle="Cours".to_string() valeur=cours options=options_cours/>
            <Selection id="evb-periode".to_string() libelle="Période".to_string() valeur=periode options=options_p/>
            {move || match grille.get() {
                Some(Ok(l)) if !l.is_empty() => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une évaluation…".to_string()))
                        .chain(l.into_iter().filter(|e| detaillable(&e.etat)).map(|e| {
                            (e.id.to_string(), format!("{} ({})", e.titre, date_longue(e.date_eval)))
                        }))
                        .collect();
                    view! { <Selection id="evb-evaluation".to_string() libelle="Évaluation".to_string() valeur=evaluation options=options/> }.into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| grille.refetch())/>
                }.into_any(),
                _ => ().into_any(),
            }}
        </div>
        {move || match Uuid::parse_str(&evaluation.get()).ok() {
            Some(id) => view! { <Dupliquer source=id cibles=cibles.clone()/> <ZoneEvaluation id=id/> }.into_any(),
            None => view! { <EtatVide titre="Choisissez une évaluation" message="Le barème détaillé se règle évaluation par évaluation."/> }.into_any(),
        }}
    }
}

/// EVA-125 : copier l'évaluation choisie, sans résultats, dans un de ses cours.
#[component]
fn Dupliquer(source: Uuid, cibles: Vec<(String, String)>) -> impl IntoView {
    let cible = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |_| {
        let (Ok(cours_cible_id), Ok(date_eval)) = (
            Uuid::parse_str(&cible.get_untracked()),
            chrono::NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d"),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez le cours et la date de la copie.".into()));
            return;
        };
        let body = DupliquerBody {
            cours_cible_id,
            evaluations: vec![DupliquerItemDto {
                evaluation_id: source,
                date_eval,
            }],
        };
        ecriture.lancer(async move {
            session::client()
                .eva3f_dupliquer(&body)
                .await
                .map(|_| "Évaluation dupliquée, sans les résultats.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Dupliquer cette évaluation"</summary>
            <div class="evb-ligne">
                <Selection id="evb-dup-cours".to_string() libelle="Dans le cours".to_string() valeur=cible options=cibles/>
                <ChampTexte id="evb-dup-date" libelle="Date de la copie" valeur=date genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Dupliquer"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

#[component]
fn ZoneEvaluation(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    // Points par élève enregistrés : la réussite se relit, sans remonter le reste de l'écran.
    let saisies = RwSignal::new(0u32);
    let bareme = LocalResource::new(move || {
        version.track();
        async move { session::client().eva3f_bareme(id).await }
    });
    view! {
        {move || match bareme.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du barème…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bareme.refetch())/>
            }.into_any(),
            Some(Ok(b)) => view! {
                <SectionBareme id=id b=b.clone() version=version/>
                {(!b.exercices.is_empty()).then(|| view! {
                    <SectionReussite id=id b=b.clone() saisies=saisies/>
                    <SectionDetail id=id version=version saisies=saisies/>
                    <SectionConversion id=id b=b.clone() version=version/>
                })}
            }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Exercices ═══════════════════════════════════

#[derive(Clone, Copy)]
struct LigneExercice {
    cle: u32,
    libelle: RwSignal<String>,
    maximum: RwSignal<String>,
}

#[component]
fn SectionBareme(id: Uuid, b: BaremeDetailleDto, version: RwSignal<u32>) -> impl IntoView {
    let phrase = phrase_bareme(&b);
    let redefinissable = b.redefinissable;
    let version_lue = b.version;
    let bareme_m = b.bareme_m;
    let prochaine = StoredValue::new(100u32);
    let lignes = RwSignal::new(
        b.exercices
            .iter()
            .filter(|x| !x.annule)
            .enumerate()
            .map(|(i, x)| LigneExercice {
                cle: i as u32,
                libelle: RwSignal::new(x.libelle.clone()),
                maximum: RwSignal::new(points_texte(x.maximum_m)),
            })
            .collect::<Vec<_>>(),
    );
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ajouter = move |_| {
        let cle = prochaine.get_value();
        prochaine.set_value(cle + 1);
        lignes.update(|l| {
            l.push(LigneExercice {
                cle,
                libelle: RwSignal::new(String::new()),
                maximum: RwSignal::new(String::new()),
            })
        });
    };
    let enregistrer = move |_| {
        let saisies: Vec<(String, String)> = lignes
            .get_untracked()
            .iter()
            .map(|l| (l.libelle.get_untracked(), l.maximum.get_untracked()))
            .collect();
        match corps_bareme(version_lue, &saisies, bareme_m) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().eva3f_definir_bareme(id, &corps).await?;
                    Ok("Barème détaillé enregistré.".to_string())
                });
            }
        }
    };
    let montrer = RwSignal::new(b.detail_visible_eleve);
    let visibilite = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let changer_visibilite = move |_| {
        let visible = montrer.get_untracked();
        visibilite.lancer(async move {
            session::client()
                .eva3f_visibilite(
                    id,
                    &VisibiliteDetailBody {
                        version_attendue: version_lue,
                        visible,
                    },
                )
                .await?;
            Ok(if visible {
                "Le détail est montré à l'élève et à sa famille."
            } else {
                "Le détail est caché à l'élève et à sa famille."
            }
            .to_string())
        });
    };
    let a_des_exercices = !b.exercices.is_empty();
    view! {
        <section class="classe-section" aria-labelledby="evb-bareme">
            <h2 id="evb-bareme">"Exercices"</h2>
            <p>{phrase}</p>
            {(!redefinissable).then(|| view! {
                <Alerte
                    niveau=Niveau::Info
                    titre="Des points sont saisis ou un exercice est annulé : les exercices ne se redéfinissent plus. Pour changer de barème, utilisez la conversion plus bas.".to_string()
                />
            })}
            {redefinissable.then(|| view! {
                <p class="texte-attenue">
                    {format!("La somme des maximums doit égaler le barème de l'évaluation ({}). Une liste vide retire le barème détaillé.", points_texte(bareme_m))}
                </p>
                <ul class="evb-exercices">
                    <For each=move || lignes.get() key=|l| l.cle let:l>
                        <li class="evb-ligne">
                            <ChampTexte id=format!("evb-ex-lib-{}", l.cle) libelle="Exercice".to_string() valeur=l.libelle/>
                            <ChampTexte
                                id=format!("evb-ex-max-{}", l.cle)
                                libelle="Points".to_string()
                                valeur=l.maximum
                                inputmode="decimal"
                            />
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lignes.update(|v| v.retain(|x| x.cle != l.cle)))>
                                "Retirer"<span class="ui-sr">" cet exercice"</span>
                            </Bouton>
                        </li>
                    </For>
                </ul>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="evb-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter un exercice"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
                        "Enregistrer les exercices"
                    </Bouton>
                </div>
                <RetourEcriture ecriture=ecriture/>
            })}
            {(!redefinissable && a_des_exercices).then(|| view! {
                <ul>
                    {b.exercices.iter().map(|x| view! {
                        <li>
                            {format!("{} : {} point(s)", x.libelle, points_texte(x.maximum_m))}
                            {x.annule.then(|| view! { " "<Badge libelle="Annulé".to_string() ton=TonEtat::Neutre/> })}
                        </li>
                    }).collect_view()}
                </ul>
            })}
            {a_des_exercices.then(|| view! {
                <Case id="evb-visible".to_string() libelle="Montrer le détail par exercice à l'élève et à sa famille".to_string() coche=montrer/>
                <Bouton variante=Variante::Secondaire en_cours=visibilite.en_cours on_click=Callback::new(changer_visibilite)>
                    "Appliquer ce choix"
                </Bouton>
                <p class="texte-attenue">
                    "Seuls les détails à jour sont montrés : si une note est changée à la main dans la grille, son détail devient périmé et disparaît pour la famille."
                </p>
                <RetourEcriture ecriture=visibilite/>
            })}
        </section>
    }
}

#[component]
fn SectionReussite(id: Uuid, b: BaremeDetailleDto, saisies: RwSignal<u32>) -> impl IntoView {
    let relu = LocalResource::new(move || {
        let n = saisies.get();
        async move {
            if n == 0 {
                return None;
            }
            session::client().eva3f_bareme(id).await.ok()
        }
    });
    let lignes = Memo::new(move |_| {
        let b = relu.get().flatten().unwrap_or_else(|| b.clone());
        b.reussite
            .iter()
            .filter_map(|r| {
                b.exercices
                    .iter()
                    .find(|x| x.id == r.exercice_id)
                    .map(|x| phrase_reussite(r, &x.libelle, x.maximum_m))
            })
            .collect::<Vec<String>>()
    });
    view! {
        <section class="classe-section" aria-labelledby="evb-reussite">
            <h2 id="evb-reussite">"Réussite par exercice"</h2>
            <p class="texte-attenue">"Des statistiques de la classe : aucun nom, aucun classement."</p>
            {move || {
                let l = lignes.get();
                if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucun détail à jour pour le moment."</p> }.into_any()
                } else {
                    view! { <ul>{l.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul> }.into_any()
                }
            }}
        </section>
    }
}

// ═══════════════════════════════════ Détail des points ═══════════════════════════════════

#[component]
fn SectionDetail(id: Uuid, version: RwSignal<u32>, saisies: RwSignal<u32>) -> impl IntoView {
    let details = LocalResource::new(move || {
        saisies.track();
        version.track();
        async move { session::client().eva3f_details(id).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="evb-detail">
            <h2 id="evb-detail">"Points par élève"</h2>
            {move || match details.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du détail…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| details.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! { <TableDetail d=d relecture=saisies/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableDetail(d: DetailsEvaluationDto, relecture: RwSignal<u32>) -> impl IntoView {
    let id = d.evaluation_id;
    let exercices: Vec<ExerciceDto> = d.exercices.clone();
    let lignes = d.eleves.clone();
    let saisies: Vec<Vec<RwSignal<String>>> = lignes
        .iter()
        .map(|l| {
            textes_initiaux(l, &exercices)
                .into_iter()
                .map(RwSignal::new)
                .collect()
        })
        .collect();
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| relecture.update(|v| *v += 1)));
    let lignes_s = StoredValue::new(lignes.clone());
    let exercices_s = StoredValue::new(exercices.clone());
    let saisies_s = StoredValue::new(saisies.clone());
    let envoyer = move |_| {
        let textes: Vec<Vec<String>> = saisies_s
            .get_value()
            .iter()
            .map(|l| l.iter().map(|s| s.get_untracked()).collect())
            .collect();
        match lignes_a_envoyer(
            &lignes_s.get_value(),
            &textes,
            &exercices_s.get_value(),
            &motif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(l) if l.is_empty() => erreur.set(Some("Rien n'a changé.".to_string())),
            Ok(l) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .eva3f_saisir_details(
                            id,
                            &ent_types::evaluations_v3f::SaisirDetailsBody { eleves: l },
                        )
                        .await?;
                    let ecrits = r.eleves.iter().filter(|c| c.issue == "ecrit").count();
                    let autres: Vec<String> = r
                        .eleves
                        .iter()
                        .filter(|c| c.issue != "ecrit" && c.issue != "inchange")
                        .map(|c| {
                            format!(
                                "{} ({})",
                                c.issue,
                                c.message.clone().unwrap_or_default()
                            )
                        })
                        .collect();
                    if autres.is_empty() {
                        Ok(format!("{ecrits} détail(s) enregistré(s)."))
                    } else {
                        Err(ApiError::Conflit(format!(
                            "{ecrits} enregistré(s) ; à revoir : {}. Rechargez puis recommencez pour ces élèves.",
                            autres.join(" ; ")
                        )))
                    }
                });
            }
        }
    };
    let entetes: Vec<_> = exercices
        .iter()
        .map(|x| {
            let t = if x.annule {
                format!("{} (annulé)", x.libelle)
            } else {
                format!("{} /{}", x.libelle, points_texte(x.maximum_m))
            };
            view! { <th scope="col">{t}</th> }
        })
        .collect();
    view! {
        <p class="texte-attenue">
            "Chaque élève reçoit un point par exercice ; sa note est la somme. Videz toute la ligne pour ne rien changer. \
             Seules les lignes modifiées sont enregistrées."
        </p>
        <div class="evb-defilement">
            <table class="ui-tableau evb-tableau">
                <caption class="ui-sr">"Points par exercice, élève par élève"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Élève"</th>
                        {entetes}
                        <th scope="col">"Total saisi"</th>
                        <th scope="col">"État"</th>
                    </tr>
                </thead>
                <tbody>
                    {lignes.into_iter().zip(saisies.into_iter()).map(|(l, champs)| {
                        let nom = format!("{} {}", l.prenom, l.nom);
                        let exo = exercices.clone();
                        let champs_total = champs.clone();
                        let exo_total = exo.clone();
                        let total = move || {
                            let t: Vec<String> = champs_total.iter().map(|c| c.get()).collect();
                            total_saisi(&t, &exo_total).map_or("—".to_string(), points_texte)
                        };
                        let etat = if l.version.is_none() {
                            "Pas de note"
                        } else if l.points_m.iter().all(Option::is_none) {
                            "Pas encore de détail"
                        } else if l.a_jour {
                            "Détail à jour"
                        } else {
                            "Détail périmé (note changée à la main)"
                        };
                        view! {
                            <tr>
                                <th scope="row">{nom.clone()}</th>
                                {champs.into_iter().zip(exo.into_iter()).enumerate().map(|(i, (c, x))| {
                                    let nom_champ = format!("{nom}, {}", x.libelle);
                                    view! {
                                        <td>
                                            <input
                                                class="ui-champ__controle evb-points"
                                                type="text"
                                                inputmode="decimal"
                                                aria-label=nom_champ
                                                id=format!("evb-pts-{}-{i}", l.eleve_id)
                                                disabled=x.annule
                                                prop:value=move || c.get()
                                                on:input=move |ev| c.set(event_target_value(&ev))
                                            />
                                        </td>
                                    }
                                }).collect_view()}
                                <td>{total}</td>
                                <td>{etat}</td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
        <ChampTexte
            id="evb-motif-detail".to_string()
            libelle="Motif (obligatoire pour une correction après l'arrêt de la période)".to_string()
            valeur=motif
        />
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
            "Enregistrer les lignes modifiées"
        </Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

// ═══════════════════════════════════ Conversion ═══════════════════════════════════

#[component]
fn SectionConversion(id: Uuid, b: BaremeDetailleDto, version: RwSignal<u32>) -> impl IntoView {
    let version_lue = b.version;
    let nouveau = RwSignal::new(String::new());
    let exercice = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let apercu = RwSignal::new(None::<(ConversionBody, ApercuConversionDto)>);
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucun exercice annulé".to_string()))
            .chain(
                b.exercices
                    .iter()
                    .filter(|x| !x.annule)
                    .map(|x| (x.id.to_string(), x.libelle.clone())),
            )
            .collect();
    // Toute modification de la demande invalide l'aperçu.
    Effect::new(move |_| {
        nouveau.track();
        exercice.track();
        apercu.set(None);
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        apercu.set(None);
        motif.set(String::new());
        nouveau.set(String::new());
        exercice.set(String::new());
    }));
    // L'aperçu n'écrit rien : son succès ne doit ni recharger le barème ni effacer l'aperçu qu'il vient de rendre
    // (le rappel de `ecriture` remet la demande à zéro, il ne vaut que pour la conversion appliquée).
    let ecriture_apercu = Ecriture::nouveau(Callback::new(|_| {}));
    let previsualiser = move |_| match corps_conversion(
        version_lue,
        &nouveau.get_untracked(),
        &exercice.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(demande) => {
            erreur.set(None);
            ecriture_apercu.lancer(async move {
                let a = session::client()
                    .eva3f_apercu_conversion(id, &demande)
                    .await?;
                let phrase = phrase_apercu(&a);
                apercu.set(Some((demande, a)));
                Ok(phrase)
            });
        }
    };
    let appliquer = move |_| {
        let Some((demande, a)) = apercu.get_untracked() else {
            erreur.set(Some("Prévisualisez d'abord la conversion.".to_string()));
            return;
        };
        match corps_application(&demande, &a, &motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .eva3f_appliquer_conversion(id, &corps)
                        .await?;
                    Ok(format!(
                        "{} note(s) convertie(s) ; le barème est maintenant de {}.",
                        r.nb_notes_converties,
                        points_texte(r.bareme_m)
                    ))
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="evb-conversion">
            <h2 id="evb-conversion">"Convertir les notes"</h2>
            <p class="texte-attenue">
                "Changer le barème (les notes sont converties) ou annuler un exercice (les notes sont recalculées sans lui). \
                 Rien n'est écrit avant l'aperçu et votre confirmation."
            </p>
            <div class="evb-ligne">
                <ChampTexte
                    id="evb-nouveau".to_string()
                    libelle="Nouveau barème (points)".to_string()
                    valeur=nouveau
                    inputmode="decimal"
                />
                <Selection id="evb-annuler".to_string() libelle="Ou annuler l'exercice".to_string() valeur=exercice options=options/>
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture_apercu.en_cours on_click=Callback::new(previsualiser)>
                "Prévisualiser la conversion"
            </Bouton>
            <RetourEcriture ecriture=ecriture_apercu/>
            {move || apercu.get().map(|(_, a)| {
                let phrase = phrase_apercu(&a);
                view! {
                    <Alerte niveau=Niveau::Info titre=phrase/>
                    <div class="evb-defilement">
                        <table class="ui-tableau evb-tableau">
                            <caption class="ui-sr">"Notes avant et après la conversion"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Élève"</th>
                                    <th scope="col">"Avant"</th>
                                    <th scope="col">"Après"</th>
                                    <th scope="col">"Calcul"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {a.lignes.into_iter().map(|l| view! {
                                    <tr>
                                        <th scope="row">{format!("{} {}", l.prenom, l.nom)}</th>
                                        <td>{points_texte(l.avant_m)}</td>
                                        <td>{points_texte(l.apres_m)}</td>
                                        <td>{libelle_source(&l.source)}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                    <ZoneTexte
                        id="evb-motif-conversion".to_string()
                        libelle="Motif de la conversion (3 à 500 caractères)".to_string()
                        valeur=motif
                        requis=true
                    />
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(appliquer)>
                        "Convertir les notes"
                    </Bouton>
                }
            })}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
