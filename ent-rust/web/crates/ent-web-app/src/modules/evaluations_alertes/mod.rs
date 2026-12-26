//! Alertes précoces (socle 21, lot V11, partie déterministe) : `/web/evaluations/alertes`.
//!
//! Une alerte est une règle écrite par des personnes : l'écran montre **pourquoi** (les faits du serveur), jamais un
//! score ni un classement (les élèves sont rangés par nom). **Aucune conséquence automatique** : la suite est donnée
//! par une personne (entretien, famille informée, cellule de veille, sans suite) et tracée. Ces vues ne sont jamais
//! servies à une famille ni à un élève. Les droits, les seuils et la journalisation des consultations sont ceux du
//! serveur ; le réglage à trois positions et le journal sont réservés à la direction (le serveur répond 403 sinon).

pub mod modele;

use ent_types::evaluations_v11::{
    AlerteDto, AlertesClasseDto, AlertesCoursDto, ChangementsEleveDto, ConsultationAlerteDto,
    DefinirReglageAlertesBody, EleveAlerteDto, ExclusionIaDto, NatureSuite, PositionAlertes,
    ReglageAlertesDto, SuiteDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Dialogue, EnTetePage, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use self::modele::{
    code_position, corps_suite, libelle_position, libelle_suite, moyenne, phrase_evolution,
    phrase_seuils,
};
use super::evaluations::ChoixPeriode;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

#[component]
pub fn PageAlertes() -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let cours = LocalResource::new(|| async { session::client().eva3_enseignements().await });
    let periode = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let un_cours = RwSignal::new(String::new());
    let direction = RwSignal::new(false);
    view! {
        <Title text="Alertes précoces"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Alertes précoces".to_string()
            sous_titre="Repérer tôt un élève en difficulté, avec les faits qui l'expliquent, et décider de la suite.".to_string()
        />
        <Alerte niveau=Niveau::Info titre="Ce que ces alertes sont".to_string()>
            "Des règles écrites, pas un modèle : chaque alerte dit pourquoi. Elles n'entraînent aucune conséquence automatique, ne sont jamais visibles des familles ni des élèves, et chaque consultation est journalisée."
        </Alerte>
        {move || match periodes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <div class="jvs-barre"><ChoixPeriode valeur=periode periodes=l/></div> }.into_any(),
        }}
        {move || match classes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucune".to_string()))
                    .chain(l.into_iter().map(|c| (c.id.to_string(), c.libelle)))
                    .collect();
                view! { <Selection id="alt-classe" libelle="Vue d'une classe (professeur principal, vie scolaire, direction)" valeur=classe options=options/> }.into_any()
            }
        }}
        {move || match cours.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de vos cours…"/> }.into_any(),
            Some(Err(_)) => view! { <p class="texte-attenue">"Vos cours ne sont pas disponibles."</p> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucun".to_string()))
                    .chain(l.into_iter().map(|c| (c.cours_id.to_string(), c.libelle)))
                    .collect();
                view! { <Selection id="alt-cours" libelle="Vue d'un de mes cours (professeur)" valeur=un_cours options=options/> }.into_any()
            }
        }}
        {move || {
            let p = Uuid::parse_str(&periode.get()).ok();
            let c = Uuid::parse_str(&classe.get()).ok();
            let k = Uuid::parse_str(&un_cours.get()).ok();
            match p {
                None => view! { <p class="texte-attenue">"Choisissez une période, puis une classe ou un cours."</p> }.into_any(),
                Some(p) => view! {
                    {c.map(|c| view! { <VueClasse classe=c periode=p/> })}
                    {k.map(|k| view! { <VueCours cours=k periode=p/> })}
                }.into_any(),
            }
        }}
        <Exclusions/>
        <section class="ra-section" aria-labelledby="alt-dir">
            <h2 id="alt-dir" class="vs-section-titre">"Réglage et journal"</h2>
            <p class="texte-attenue">"Réservé à la direction."</p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| direction.update(|d| *d = !*d))>
                    {move || if direction.get() { "Masquer" } else { "Afficher le réglage et le journal" }}
                </Bouton>
            </div>
            {move || direction.get().then(|| view! { <Reglage/><Journal/> })}
        </section>
    }
}

// ═══════════════════════════ Vue d'une classe ═══════════════════════════

#[component]
fn VueClasse(classe: Uuid, periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .eva11_alertes_classe(classe, periode)
                .await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="ra-section" aria-labelledby="alt-classe-titre">
            <h2 id="alt-classe-titre" class="vs-section-titre">"Élèves en alerte dans la classe"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des alertes de la classe…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <ContenuClasse d=d periode=periode ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuClasse(d: AlertesClasseDto, periode: Uuid, ecriture: Ecriture) -> impl IntoView {
    let vide = d.eleves.is_empty();
    view! {
        <p class="texte-attenue">{format!("{} · {} élève(s) · {}", d.classe_libelle, d.effectif, phrase_seuils(&d.seuils))}</p>
        {(!d.avertissements.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Ce que le calcul n'a pas pu établir".to_string()>
                <ul>{d.avertissements.iter().map(|a| view! { <li>{a.clone()}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {vide.then(|| view! { <p class="texte-attenue">"Aucun élève n'est en alerte."</p> })}
        <ul class="dis-personnes">
            {d.eleves.into_iter().map(|e| view! { <LigneEleve e=e periode=periode ecriture=ecriture/> }).collect_view()}
        </ul>
        <p class="texte-attenue">{d.mention}</p>
    }
}

#[component]
fn ListeAlertes(alertes: Vec<AlerteDto>) -> impl IntoView {
    view! {
        <ul>
            {alertes.into_iter().map(|a| view! {
                <li>
                    <strong>{a.libelle}</strong>
                    <ul>{a.faits.into_iter().map(|f| view! { <li>{f}</li> }).collect_view()}</ul>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
fn LigneEleve(e: EleveAlerteDto, periode: Uuid, ecriture: Ecriture) -> impl IntoView {
    let eleve = e.eleve_id;
    let ouvert_changements = RwSignal::new(false);
    let ouvert_suite = RwSignal::new(false);
    let nature = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let poser = move |_| match corps_suite(
        periode,
        &nature.get_untracked(),
        &commentaire.get_untracked(),
    ) {
        Ok(corps) => {
            ouvert_suite.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva11_poser_suite(eleve, &corps)
                    .await
                    .map(|_| "Suite enregistrée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let natures: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            NatureSuite::TOUTES
                .iter()
                .map(|n| (n.as_str().to_string(), libelle_suite(*n).to_string())),
        )
        .collect();
    let suite = e
        .derniere_suite
        .clone()
        .map(|s| libelle_suite(s.nature).to_string());
    view! {
        <li class="dis-personne">
            <p>
                <strong>{format!("{} {}", e.prenom, e.nom)}</strong>
                " · moyenne "{moyenne(e.moyenne_generale_m)}
                " (avant : "{moyenne(e.moyenne_generale_precedente_m)}")"
            </p>
            <ListeAlertes alertes=e.alertes/>
            {suite.map(|s| view! { <p><Badge libelle=s ton=TonEtat::Info/>" dernière suite donnée"</p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_changements.set(true))>"Ce qui a changé"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert_suite.set(true))>"Donner une suite"</Bouton>
            </div>
            <Dialogue ouvert=ouvert_changements titre="Ce qui a changé depuis la période précédente".to_string() id=format!("alt-chg-{eleve}")>
                {move || ouvert_changements.get().then(|| view! { <Changements eleve=eleve periode=periode/> })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_changements.set(false))>"Fermer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=ouvert_suite titre="Donner une suite".to_string() id=format!("alt-suite-{eleve}")>
                <p class="texte-attenue">"La suite est décidée par vous et tracée. Rien n'est envoyé automatiquement."</p>
                <Selection id=format!("alt-nature-{eleve}") libelle="Suite donnée" valeur=nature options=natures requis=true/>
                <ZoneTexte id=format!("alt-com-{eleve}") libelle="Commentaire (facultatif, 500 caractères au plus)" valeur=commentaire/>
                <p class="texte-attenue">"N'écrivez aucune information de santé ni motif d'absence."</p>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_suite.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(poser)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn Changements(eleve: Uuid, periode: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session::client().eva11_changements(eleve, periode).await
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des changements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(c)) => view! { <ContenuChangements c=c/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuChangements(c: ChangementsEleveDto) -> impl IntoView {
    let suites: Vec<SuiteDto> = c.suites.clone();
    view! {
        <p><strong>"Moyenne générale : "</strong>{phrase_evolution(&c.generale)}</p>
        <h4>"Matières"</h4>
        <ul>{c.matieres.iter().map(|m| view! { <li>{phrase_evolution(m)}</li> }).collect_view()}</ul>
        {(!c.alertes_nouvelles.is_empty()).then(|| view! {
            <h4>"Nouvelles alertes"</h4>
            <ListeAlertes alertes=c.alertes_nouvelles.clone()/>
        })}
        {(!c.alertes_levees.is_empty()).then(|| view! {
            <p>{format!("Alertes levées : {}", c.alertes_levees.iter().map(|r| r.libelle()).collect::<Vec<_>>().join(", "))}</p>
        })}
        {(!c.alertes_maintenues.is_empty()).then(|| view! {
            <p>{format!("Alertes maintenues : {}", c.alertes_maintenues.iter().map(|r| r.libelle()).collect::<Vec<_>>().join(", "))}</p>
        })}
        {(!c.appreciations_precedentes.is_empty()).then(|| view! {
            <h4>"Appréciations de la période précédente"</h4>
            <ul>{c.appreciations_precedentes.iter().map(|a| view! { <li>{a.texte.clone()}</li> }).collect_view()}</ul>
        })}
        {(!suites.is_empty()).then(|| view! {
            <h4>"Suites données"</h4>
            <ul>
                {suites.iter().map(|s| view! {
                    <li>
                        {libelle_suite(s.nature)}" · "{date_heure_paris(s.le)}
                        {s.commentaire.clone().map(|t| format!(" · {t}"))}
                    </li>
                }).collect_view()}
            </ul>
        })}
        {c.avertissements.iter().map(|a| view! { <p class="texte-attenue">{a.clone()}</p> }).collect_view()}
    }
}

// ═══════════════════════════ Vue d'un cours ═══════════════════════════

#[component]
fn VueCours(cours: Uuid, periode: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session::client().eva11_alertes_cours(cours, periode).await
    });
    view! {
        <section class="ra-section" aria-labelledby="alt-cours-titre">
            <h2 id="alt-cours-titre" class="vs-section-titre">"Élèves sous le seuil dans mon cours"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des alertes du cours…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <ContenuCours d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuCours(d: AlertesCoursDto) -> impl IntoView {
    let vide = d.eleves.is_empty();
    view! {
        <p class="texte-attenue">
            {format!("{} · {} élève(s) · {} sous le seuil de {}", d.cours_libelle, d.effectif, d.sous_seuil, moyenne(Some(d.seuils.note_basse_m)))}
        </p>
        {vide.then(|| view! { <p class="texte-attenue">"Aucun élève n'est sous le seuil."</p> })}
        <ul class="dis-personnes">
            {d.eleves.into_iter().map(|e| view! {
                <li class="dis-personne">
                    <p><strong>{format!("{} {}", e.prenom, e.nom)}</strong>" · moyenne du cours "{moyenne(e.moyenne_cours_m)}</p>
                    <ListeAlertes alertes=e.alertes/>
                </li>
            }).collect_view()}
        </ul>
        <p class="texte-attenue">{d.mention}</p>
    }
}

// ═══════════════════════════ Ce que l'IA ne fait pas ═══════════════════════════

#[component]
fn Exclusions() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva11_exclusions_ia().await });
    view! {
        <section class="ra-section" aria-labelledby="alt-ia">
            <h2 id="alt-ia" class="vs-section-titre">"Ce que l'IA ne fait pas"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des exclusions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ListeExclusions l=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeExclusions(l: Vec<ExclusionIaDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|x| view! {
                <li class="dis-personne">
                    <p><strong>{x.ce_que_l_ia_ne_fait_pas}</strong></p>
                    <p class="texte-attenue">{x.raison}</p>
                </li>
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════ Réglage et journal (direction) ═══════════════════════════

#[component]
fn Reglage() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let annee = RwSignal::new(String::new());
    view! {
        <h3>"Réglage des alertes"</h3>
        {move || match annees.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                if annee.get_untracked().is_empty() {
                    if let Some(c) = l.iter().find(|a| a.courante).or(l.first()) {
                        annee.set(c.id.to_string());
                    }
                }
                let options: Vec<(String, String)> = l.into_iter().map(|a| (a.id.to_string(), a.libelle)).collect();
                view! { <Selection id="alt-annee" libelle="Année scolaire" valeur=annee options=options/> }.into_any()
            }
        }}
        {move || Uuid::parse_str(&annee.get()).ok().map(|a| view! { <ReglageAnnee annee=a/> })}
    }
}

#[component]
fn ReglageAnnee(annee: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva11_reglage(annee).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du réglage…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <ContenuReglage r=r annee=annee ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuReglage(r: ReglageAlertesDto, annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let position = RwSignal::new(code_position(r.seuils.position).to_string());
    let options: Vec<(String, String)> = PositionAlertes::TOUTES
        .iter()
        .map(|p| {
            (
                code_position(*p).to_string(),
                libelle_position(*p).to_string(),
            )
        })
        .collect();
    let appliquer = move |_| match PositionAlertes::parse(&position.get_untracked()) {
        Some(p) => {
            ecriture.lancer(async move {
                session::client()
                    .eva11_definir_reglage(&DefinirReglageAlertesBody {
                        annee_id: annee,
                        position: p,
                    })
                    .await
                    .map(|_| "Réglage enregistré.".to_string())
            });
        }
        None => ecriture
            .erreur
            .set(Some("Choisissez une position.".to_string())),
    };
    view! {
        <Selection id="alt-position" libelle="Position" valeur=position options=options/>
        <ul>
            {r.positions.iter().map(|s| view! {
                <li><strong>{libelle_position(s.position)}</strong>" : "{phrase_seuils(s)}</li>
            }).collect_view()}
        </ul>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(appliquer)>"Appliquer"</Bouton>
        </div>
    }
}

#[component]
fn Journal() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().eva11_consultations().await });
    view! {
        <h3>"Journal des consultations"</h3>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune consultation."</p> }.into_any(),
            Some(Ok(l)) => view! { <ListeConsultations l=l/> }.into_any(),
        }}
    }
}

#[component]
fn ListeConsultations(l: Vec<ConsultationAlerteDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|c| view! {
                <li class="dis-personne">{format!("{} · {}", date_heure_paris(c.le), c.vue)}</li>
            }).collect_view()}
        </ul>
    }
}
