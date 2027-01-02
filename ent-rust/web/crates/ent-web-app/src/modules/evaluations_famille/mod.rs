//! Relevé expliqué de la famille et de l'élève (socle 21, lot V7) : `/web/evaluations/eleves/:id/detail`.
//!
//! Le relevé de la période (publié seulement, moyenne **provisoire** tant que les notes de la classe ne sont pas
//! arrêtées, expliquée ligne à ligne), ce qui vient (évaluations annoncées, rattrapages, dispenses), le projet
//! d'évaluation (règles et coefficients), les demandes de révision (un message tracé au professeur, pas un recours),
//! la simulation d'une note (élève seulement, rien n'est enregistré) et le glossaire.
//!
//! Règles d'écran : tout vient du serveur et rien n'est recalculé ici (moyennes, explications, statistiques sous seuil
//! d'effectif, médiane si l'établissement la montre) ; **des statistiques, jamais un classement**. Les droits (lien
//! « voir les notes », compte de l'élève) sont ceux du serveur, dont l'écran montre le refus tel quel.

pub mod modele;

use ent_types::evaluations_v7::{
    AVenirDto, EntreeGlossaireDto, MatiereReleveDto, ProjetEvaluationDto, ReleveV7Dto,
    ResultatReleveDto, RevisionDto, MENTION_SIMULATION,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use self::modele::{
    corps_revision, corps_simulation, libelle_categorie_glossaire, libelle_etat_revision,
    libelle_nature_rattrapage, moyenne, phrase_simulation, phrase_stats, texte_resultat,
};
use super::evaluations::{lien_eleve, ChoixPeriode};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PageReleveExplique() -> impl IntoView {
    let p = use_params_map();
    let id = Memo::new(move |_| {
        p.with(|p| p.get("id"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    view! {
        <Title text="Relevé expliqué"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Relevé expliqué".to_string()
            sous_titre="Vos notes publiées, comment les moyennes se calculent, ce qui vient et vos demandes.".to_string()
        />
        {move || match id.get() {
            Some(e) => view! { <p class="eva-periode"><a href=lien_eleve(e)>"Notes et bulletins"</a>" · "<a href=format!("/web/competences/eleves/{e}")>"Compétences travaillées"</a></p><Contenu eleve=e/> }.into_any(),
            None => view! { <EtatVide titre="Élève introuvable" message="Adresse invalide."/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(eleve: Uuid) -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    let choix = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        {move || match periodes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <div class="jvs-barre"><ChoixPeriode valeur=choix periodes=l/></div> }.into_any(),
        }}
        <RetourEcriture ecriture=ecriture/>
        {move || Uuid::parse_str(&choix.get()).ok().map(|p| view! {
            <Releve eleve=eleve periode=p version=version ecriture=ecriture/>
            <Projet eleve=eleve periode=p/>
        })}
        <AVenir eleve=eleve/>
        <Revisions eleve=eleve version=version ecriture=ecriture/>
        <Glossaire/>
    }
}

// ═══════════════════════════ Relevé ═══════════════════════════

#[component]
fn Releve(eleve: Uuid, periode: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let releve = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva7_releve(eleve, periode).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="rel-titre">
            <h2 id="rel-titre" class="vs-section-titre">"Relevé de la période"</h2>
            {move || match releve.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement du relevé…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| releve.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <ContenuReleve r=r eleve=eleve ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuReleve(r: ReleveV7Dto, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let c = r.calendrier.clone();
    let est_eleve = !use_droits().get_untracked().portail_famille;
    let matieres_simulables: Vec<(String, String)> = r
        .matieres
        .iter()
        .filter_map(|m| {
            m.matiere_id
                .map(|id| (id.to_string(), m.matiere_libelle.clone()))
        })
        .collect();
    let periode = r.periode_id;
    view! {
        {r.mention_provisoire.clone().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
        <p class="texte-attenue">
            {format!("{} · du {} au {}", r.periode_libelle, date_longue(c.date_debut), date_longue(c.date_fin))}
            {c.date_arret.map(|d| format!(" · arrêt des notes le {}", date_longue(d)))}
            {c.date_conseil.map(|d| format!(" · conseil de classe le {}", date_longue(d)))}
        </p>
        {r.matieres.into_iter().map(|m| view! { <Matiere m=m eleve=eleve ecriture=ecriture/> }).collect_view()}
        <p class="eva-generale">
            <strong>"Moyenne générale : "</strong>{moyenne(r.moyenne_generale_m)}
            {r.provisoire.then_some(" (provisoire)")}
        </p>
        {r.mention_annuelle.clone().map(|mention| view! {
            <p class="eva-generale">
                <strong>"Moyenne de l'année : "</strong>{moyenne(r.moyenne_annuelle_m)}
                <span class="texte-attenue">" "{mention}</span>
            </p>
        })}
        {(!r.explication_generale.is_empty()).then(|| view! {
            <ul>{r.explication_generale.iter().map(|l| view! { <li>{l.clone()}</li> }).collect_view()}</ul>
        })}
        {(!r.retirees.is_empty()).then(|| view! {
            <h3>"Résultats retirés pour vérification"</h3>
            <ul>
                {r.retirees.iter().map(|e| view! {
                    <li>{format!("{} — {} ({}) : {}", e.matiere_libelle, e.titre, date_longue(e.date_eval), e.mention)}</li>
                }).collect_view()}
            </ul>
        })}
        {est_eleve.then(|| view! { <Simulation eleve=eleve periode=periode matieres=matieres_simulables/> })}
    }
}

#[component]
fn Matiere(m: MatiereReleveDto, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    view! {
        <article class="ra-section" aria-label=m.matiere_libelle.clone()>
            <h3>
                {m.matiere_libelle.clone()}" — moyenne "<strong>{moyenne(m.moyenne_m)}</strong>
                {m.hors_moyenne_generale.then_some(" (hors moyenne générale)")}
            {m.moyenne_annuelle_m.map(|a| view! { <span class="texte-attenue">" · année : "{moyenne(Some(a))}</span> })}
            </h3>
            {(!m.explication.is_empty()).then(|| view! {
                <ul class="texte-attenue">{m.explication.iter().map(|l| view! { <li>{l.clone()}</li> }).collect_view()}</ul>
            })}
            <ul class="dis-personnes">
                {m.resultats.into_iter().map(|r| view! { <LigneResultat r=r eleve=eleve ecriture=ecriture/> }).collect_view()}
            </ul>
        </article>
    }
}

#[component]
fn LigneResultat(r: ResultatReleveDto, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let evaluation = r.evaluation_id;
    let ouvert = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let confirmer = move |_| match corps_revision(eleve, evaluation, &message.get()) {
        Ok(corps) => {
            ouvert.set(false);
            message.set(String::new());
            ecriture.lancer(async move {
                session::client()
                    .eva7_demander_revision(&corps)
                    .await
                    .map(|_| "Votre demande est transmise au professeur.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let stats = r.stats.as_ref().map(phrase_stats);
    view! {
        <li class="dis-personne">
            <p>
                <strong>{r.titre.clone()}</strong>" — "{date_longue(r.date_eval)}" : "
                <strong>{texte_resultat(&r)}</strong>
                {(r.coef_m != 1_000).then(|| format!(" (coefficient {})", modele::points(r.coef_m)))}
            </p>
            {r.commentaire.clone().map(|c| view! { <p class="dis-recit">{c}</p> })}
            {stats.map(|s| view! { <p class="texte-attenue">{s}</p> })}
            {r.valeur_m.is_some().then(|| view! { <Detail eleve=eleve evaluation=evaluation/> })}
            {r.revision_possible.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Demander une révision"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre=format!("Révision : {}", r.titre) id=format!("rev-dialogue-{evaluation}")>
                <p>"C'est un message tracé à votre professeur, pas un recours. Rien ne change sans son geste ou celui de la direction."</p>
                <ZoneTexte id=format!("rev-message-{evaluation}") libelle="Ce qui vous semble à revoir".to_string() valeur=message requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Envoyer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

/// EVA-264 : le détail par exercice, quand le professeur a choisi de le montrer.
#[component]
fn Detail(eleve: Uuid, evaluation: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let detail = LocalResource::new(move || {
        let montrer = ouvert.get();
        async move {
            if !montrer {
                return None;
            }
            Some(
                session::client()
                    .eva3f_detail_famille(eleve, evaluation)
                    .await,
            )
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Détail par exercice"</Bouton>
        {move || detail.get().flatten().filter(|_| ouvert.get()).map(|d| match d {
            Err(_) => view! { <p class="texte-attenue">"Le détail de cette évaluation n'est pas communiqué."</p> }.into_any(),
            Ok(d) => view! {
                <ul class="dis-personnes">
                    {d.exercices.into_iter().map(|x| {
                        let points = if x.annule {
                            "exercice annulé".to_string()
                        } else {
                            format!("{} sur {}", x.points_m.map_or("—".to_string(), modele::points), modele::points(x.maximum_m))
                        };
                        view! { <li class="dis-personne">{format!("{} : {points}", x.libelle)}</li> }
                    }).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

// ═══════════════════════════ Simulation (élève) ═══════════════════════════

#[component]
fn Simulation(eleve: Uuid, periode: Uuid, matieres: Vec<(String, String)>) -> impl IntoView {
    let matiere = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let bareme = RwSignal::new(String::new());
    let coef = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultat = RwSignal::new(None::<Vec<String>>);
    let en_cours = RwSignal::new(false);
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(matieres)
        .collect();
    let simuler = move |_| match corps_simulation(
        periode,
        &matiere.get(),
        &note.get(),
        &bareme.get(),
        &coef.get(),
    ) {
        Ok(corps) => {
            erreur.set(None);
            en_cours.set(true);
            leptos::task::spawn_local(async move {
                match session::client().eva7_simuler(eleve, &corps).await {
                    Ok(s) => resultat.set(Some(vec![
                        phrase_simulation(
                            s.matiere_avant_m,
                            s.matiere_apres_m,
                            "Moyenne de la matière",
                        ),
                        phrase_simulation(
                            s.generale_avant_m,
                            s.generale_apres_m,
                            "Moyenne générale",
                        ),
                        s.mention,
                    ])),
                    Err(e) => {
                        resultat.set(None);
                        erreur.set(Some(e.to_string()));
                    }
                }
                en_cours.set(false);
            });
        }
        Err(m) => erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="sim-titre">
            <h2 id="sim-titre" class="vs-section-titre">"Et si j'avais… ? (simulation)"</h2>
            <p class="texte-attenue">{MENTION_SIMULATION}</p>
            <Selection id="sim-matiere" libelle="Matière" valeur=matiere options=choix/>
            <ChampTexte id="sim-note".to_string() libelle="Note imaginée".to_string() valeur=note/>
            <ChampTexte id="sim-bareme".to_string() libelle="Barème (facultatif, 20 par défaut)".to_string() valeur=bareme/>
            <ChampTexte id="sim-coef".to_string() libelle="Coefficient (facultatif, 1 par défaut)".to_string() valeur=coef/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || en_cours.get()) on_click=Callback::new(simuler)>"Simuler"</Bouton>
            {move || resultat.get().map(|l| view! {
                <ul aria-live="polite">{l.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}

// ═══════════════════════════ À venir ═══════════════════════════

#[component]
fn AVenir(eleve: Uuid) -> impl IntoView {
    let a_venir =
        LocalResource::new(move || async move { session::client().eva7_a_venir(eleve).await });
    view! {
        <section class="ra-section" aria-labelledby="av-titre">
            <h2 id="av-titre" class="vs-section-titre">"Ce qui vient"</h2>
            {move || match a_venir.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de ce qui vient…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_venir.refetch())/> }.into_any(),
                Some(Ok(a)) => view! { <ContenuAVenir a=a/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuAVenir(a: AVenirDto) -> impl IntoView {
    if a.evaluations.is_empty() && a.rattrapages.is_empty() && a.dispenses.is_empty() {
        return view! { <p class="texte-attenue">"Aucune évaluation annoncée dans les prochaines semaines."</p> }.into_any();
    }
    view! {
        {(!a.evaluations.is_empty()).then(|| view! {
            <h3>"Évaluations annoncées"</h3>
            <ul>
                {a.evaluations.iter().map(|e| view! {
                    <li>{format!("{} — {} : {}", date_longue(e.date_eval), e.matiere_libelle, e.titre)}</li>
                }).collect_view()}
            </ul>
        })}
        {(!a.rattrapages.is_empty()).then(|| view! {
            <h3>"Rattrapages et évaluations de remplacement"</h3>
            <ul>
                {a.rattrapages.iter().map(|r| view! {
                    <li>{format!(
                        "{} — {} le {}{}{} ({})",
                        libelle_nature_rattrapage(&r.nature), r.matiere_libelle, date_longue(r.prevu_le),
                        r.heure.as_deref().map(|h| format!(" à {h}")).unwrap_or_default(),
                        r.lieu.as_deref().map(|l| format!(", {l}")).unwrap_or_default(),
                        r.modalite
                    )}</li>
                }).collect_view()}
            </ul>
        })}
        {(!a.dispenses.is_empty()).then(|| view! {
            <h3>"Dispenses en vigueur"</h3>
            <ul>
                {a.dispenses.iter().map(|d| view! {
                    <li>{format!(
                        "{} : {} depuis le {}{}",
                        d.matiere_libelle, d.libelle, date_longue(d.du),
                        d.au.map(|x| format!(" jusqu'au {}", date_longue(x))).unwrap_or_default()
                    )}</li>
                }).collect_view()}
            </ul>
        })}
    }
    .into_any()
}

// ═══════════════════════════ Projet d'évaluation ═══════════════════════════

#[component]
fn Projet(eleve: Uuid, periode: Uuid) -> impl IntoView {
    let projet =
        LocalResource::new(
            move || async move { session::client().eva7_projet(eleve, periode).await },
        );
    view! {
        <section class="ra-section" aria-labelledby="pro-titre">
            <h2 id="pro-titre" class="vs-section-titre">"Comment les moyennes se calculent"</h2>
            {move || match projet.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du projet d'évaluation…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| projet.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <ContenuProjet p=p/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuProjet(p: ProjetEvaluationDto) -> impl IntoView {
    view! {
        <p class="texte-attenue">{format!("Échelle de l'établissement : sur {}.", modele::points(p.echelle_m))}</p>
        <ul>{p.regles.iter().map(|r| view! { <li>{r.clone()}</li> }).collect_view()}</ul>
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Coefficients des matières"</caption>
            <thead><tr><th scope="col">"Matière"</th><th scope="col">"Coefficient"</th></tr></thead>
            <tbody>
                {p.coefficients.iter().map(|c| view! {
                    <tr>
                        <th scope="row">{c.matiere_libelle.clone()}</th>
                        <td>
                            {c.coef_m.map_or_else(|| "—".to_string(), modele::points)}
                            {c.hors_moyenne_generale.then_some(" · hors moyenne générale")}
                        </td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════ Demandes de révision ═══════════════════════════

#[component]
fn Revisions(eleve: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva7_mes_revisions(eleve).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="revs-titre">
            <h2 id="revs-titre" class="vs-section-titre">"Mes demandes de révision"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune demande de révision."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|r| view! { <LigneRevision r=r ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRevision(r: RevisionDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let ouverte = r.etat == "ouverte";
    let ton = match r.etat.as_str() {
        "repondue" => TonEtat::Ok,
        "ouverte" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    };
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva7_retirer_revision(id)
                .await
                .map(|_| "Demande retirée.".to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{format!("{} — {}", r.matiere_libelle, r.evaluation_titre)}</strong>" "
                <Badge libelle=libelle_etat_revision(&r.etat).to_string() ton=ton/>
            </p>
            <p class="dis-recit">{r.message.clone()}</p>
            <p class="texte-attenue">{format!("Envoyée le {}", date_heure_paris(r.cree_le))}</p>
            {r.reponse.clone().map(|t| view! {
                <p><strong>"Réponse : "</strong>{t}</p>
            })}
            {ouverte.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new(retirer)>"Retirer ma demande"</Bouton>
                </div>
            })}
        </li>
    }
}

// ═══════════════════════════ Glossaire ═══════════════════════════

#[component]
fn Glossaire() -> impl IntoView {
    let g = LocalResource::new(|| async { session::client().eva7_glossaire().await });
    view! {
        <section class="ra-section" aria-labelledby="glo-titre">
            <h2 id="glo-titre" class="vs-section-titre">"Glossaire"</h2>
            {move || match g.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du glossaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| g.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ContenuGlossaire l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuGlossaire(l: Vec<EntreeGlossaireDto>) -> impl IntoView {
    let categories = ["statut", "mention", "statistique"];
    view! {
        {categories.into_iter().map(|c| {
            let entrees: Vec<EntreeGlossaireDto> = l.iter().filter(|e| e.categorie == c).cloned().collect();
            view! {
                <details>
                    <summary>{libelle_categorie_glossaire(c)}</summary>
                    <dl class="dis-definitions">
                        {entrees.into_iter().map(|e| view! {
                            <dt>{e.terme}{(!e.abreviation.is_empty()).then(|| format!(" ({})", e.abreviation))}</dt>
                            <dd>{e.definition}</dd>
                        }).collect_view()}
                    </dl>
                </details>
            }
        }).collect_view()}
    }
}
