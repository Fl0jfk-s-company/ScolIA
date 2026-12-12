//! Construction d'un formulaire : sections, questions, conditions d'affichage et audience en lignes. Le serveur contrôle les
//! types, la sensibilité, les conditions sans boucle, la portée de l'audience et le figement de la version publiée.

use ent_types::frm::{
    ApercuAudienceFrm, CritereFrm, FrmQuestionDto, FrmStructureDto, LibelleFrmBody,
    NouvelleConditionBody, NouvelleSectionBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, Taille, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    composer_question, libelle_critere, libelle_sensibilite, libelle_type_question, options_types,
    phrase_audience, type_a_condition, type_a_lignes, type_a_options, type_numerique,
    SaisieQuestion,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Structure(
    id: Uuid,
    modifiable: bool,
    structure: LocalResource<Result<FrmStructureDto, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <section class="ra-section" aria-labelledby="frm-structure">
            <h2 id="frm-structure" class="vs-section-titre">"Questions"</h2>
            {move || match structure.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des questions…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| structure.refetch())/>
                }
                .into_any(),
                Some(Ok(s)) => view! { <Sections id=id modifiable=modifiable s=s ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Sections(id: Uuid, modifiable: bool, s: FrmStructureDto, ecriture: Ecriture) -> impl IntoView {
    let modifiable = modifiable && !s.publiee;
    let toutes: Vec<FrmQuestionDto> = s
        .sections
        .iter()
        .flat_map(|sec| sec.questions.clone())
        .collect();
    let sections: Vec<(Uuid, String)> = s
        .sections
        .iter()
        .map(|sec| (sec.id, sec.titre.clone()))
        .collect();
    let vide = s.sections.is_empty();
    view! {
        <p class="texte-attenue">
            {format!("Version {}{}.", s.numero, if s.publiee { " (publiée, figée)" } else { " (brouillon)" })}
        </p>
        {vide.then(|| view! {
            <EtatVide titre="Aucune section" message="Ajoutez une section, puis ses questions."/>
        })}
        {s.sections.into_iter().map(|sec| view! {
            <div class="frm-section">
                <h3>{sec.titre.clone()}</h3>
                {sec.aide.clone().map(|a| view! { <p class="texte-attenue">{a}</p> })}
                <ol class="jvs-liste">
                    {sec.questions.into_iter().map(|q| view! {
                        <LigneQuestion id=id q=q modifiable=modifiable ecriture=ecriture/>
                    }).collect_view()}
                </ol>
            </div>
        }).collect_view()}
        {modifiable.then(|| view! {
            <AjouterSection id=id ecriture=ecriture/>
            {(!sections.is_empty()).then(|| view! {
                <AjouterQuestion id=id sections=sections.clone() ecriture=ecriture/>
            })}
            {(toutes.iter().any(|q| type_a_condition(&q.type_question)) && toutes.len() > 1).then(|| view! {
                <AjouterCondition id=id questions=toutes.clone() ecriture=ecriture/>
            })}
        })}
    }
}

#[component]
fn LigneQuestion(
    id: Uuid,
    q: FrmQuestionDto,
    modifiable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let qid = q.id;
    let libelle = RwSignal::new(q.libelle.clone());
    let detail = {
        let mut d = libelle_type_question(&q.type_question).to_string();
        if q.obligatoire {
            d.push_str(" · obligatoire");
        }
        if q.sensibilite != "C0" {
            d.push_str(&format!(" · {}", libelle_sensibilite(&q.sensibilite)));
        }
        if !q.options.is_empty() {
            d.push_str(&format!(
                " · {}",
                q.options
                    .iter()
                    .map(|o| o.libelle.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !q.lignes.is_empty() {
            d.push_str(&format!(
                " · lignes : {}",
                q.lignes
                    .iter()
                    .map(|o| o.libelle.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !q.conditions.is_empty() {
            d.push_str(&format!(
                " · {} condition(s) d'affichage",
                q.conditions.len()
            ));
        }
        d
    };
    let accessible = format!("Retirer la question {}", q.libelle);
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{q.libelle.clone()}</strong>
                <p class="texte-attenue">{detail}</p>
            </div>
            {modifiable.then(|| view! {
                <div class="ra-actions">
                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=accessible
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().frm_retirer_question(id, qid).await?;
                                Ok("Question retirée.".to_string())
                            });
                        })>"Retirer"</Bouton>
                </div>
            })}
            {(!modifiable).then(|| view! {
                <CorrigerLibelle id=id qid=qid libelle=libelle ecriture=ecriture/>
            })}
        </li>
    }
}

/// Correction de libellé d'une question d'une version publiée : tracée par le serveur (l'ancienne valeur est conservée).
#[component]
fn CorrigerLibelle(
    id: Uuid,
    qid: Uuid,
    libelle: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        {move || if ouvert.get() {
            view! {
                <form on:submit=move |ev| {
                    ev.prevent_default();
                    let l = libelle.get_untracked();
                    if l.trim().is_empty() {
                        ecriture.erreur.set(Some("Le libellé est obligatoire.".into()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client()
                            .frm_corriger_libelle(id, qid, &LibelleFrmBody { libelle: l.trim().to_string(), aide: None })
                            .await?;
                        Ok("Libellé corrigé (l'ancien est conservé).".to_string())
                    });
                    ouvert.set(false);
                }>
                    <ChampTexte id=format!("frm-lib-{qid}") libelle="Libellé corrigé" valeur=libelle requis=true/>
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Corriger"</Bouton>
                </form>
            }.into_any()
        } else {
            view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| ouvert.set(true))>"Corriger le libellé"</Bouton>
            }.into_any()
        }}
    }
}

#[component]
fn AjouterSection(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let aide = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <form class="frm-ajout" on:submit=move |ev| {
            ev.prevent_default();
            let t = titre.get_untracked();
            if t.trim().is_empty() {
                erreur.set(Some("Le titre de la section est obligatoire.".into()));
                return;
            }
            erreur.set(None);
            let a = Some(aide.get_untracked().trim().to_string()).filter(|a| !a.is_empty());
            ecriture.lancer(async move {
                session::client()
                    .frm_ajouter_section(id, &NouvelleSectionBody { titre: t.trim().to_string(), aide: a })
                    .await?;
                Ok("Section ajoutée.".to_string())
            });
            titre.set(String::new());
            aide.set(String::new());
        }>
            <h3 class="vs-section-titre">"Ajouter une section"</h3>
            <ChampTexte id="frm-s-titre" libelle="Titre de la section" valeur=titre requis=true/>
            <ChampTexte id="frm-s-aide" libelle="Aide (facultative)" valeur=aide/>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la section"</Bouton>
        </form>
    }
}

#[component]
fn AjouterQuestion(id: Uuid, sections: Vec<(Uuid, String)>, ecriture: Ecriture) -> impl IntoView {
    let section = RwSignal::new(sections.last().map(|s| s.0.to_string()).unwrap_or_default());
    let type_question = RwSignal::new("texte_court".to_string());
    let libelle = RwSignal::new(String::new());
    let aide = RwSignal::new(String::new());
    let obligatoire = RwSignal::new(false);
    let sensibilite = RwSignal::new("C0".to_string());
    let minimum = RwSignal::new(String::new());
    let maximum = RwSignal::new(String::new());
    let longueur = RwSignal::new(String::new());
    let options = RwSignal::new(String::new());
    let lignes = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options_sections: Vec<(String, String)> = sections
        .iter()
        .map(|(i, t)| (i.to_string(), t.clone()))
        .collect();
    view! {
        <form class="frm-ajout" on:submit=move |ev| {
            ev.prevent_default();
            let saisie = SaisieQuestion {
                section_id: section.get_untracked(),
                type_question: type_question.get_untracked(),
                libelle: libelle.get_untracked(),
                aide: aide.get_untracked(),
                obligatoire: obligatoire.get_untracked(),
                sensibilite: sensibilite.get_untracked(),
                min_nombre: minimum.get_untracked(),
                max_nombre: maximum.get_untracked(),
                longueur_max: longueur.get_untracked(),
                options: options.get_untracked(),
                lignes: lignes.get_untracked(),
            };
            match composer_question(&saisie) {
                Err(m) => erreur.set(Some(m)),
                Ok(body) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().frm_ajouter_question(id, &body).await?;
                        Ok("Question ajoutée.".to_string())
                    });
                    libelle.set(String::new());
                    aide.set(String::new());
                    options.set(String::new());
                    lignes.set(String::new());
                }
            }
        }>
            <h3 class="vs-section-titre">"Ajouter une question"</h3>
            <Selection
                id="frm-q-section"
                libelle="Section"
                valeur=section
                options=options_sections
            />
            <Selection
                id="frm-q-type"
                libelle="Type de question"
                valeur=type_question
                options=options_types()
            />
            <ChampTexte id="frm-q-libelle" libelle="Libellé" valeur=libelle requis=true/>
            <ChampTexte id="frm-q-aide" libelle="Aide (facultative)" valeur=aide/>
            {move || type_a_options(&type_question.get()).then(|| view! {
                <ZoneTexte id="frm-q-options" libelle="Options (une par ligne)" valeur=options requis=true/>
            })}
            {move || type_a_lignes(&type_question.get()).then(|| view! {
                <ZoneTexte id="frm-q-lignes" libelle="Lignes de la grille (une par ligne)" valeur=lignes requis=true/>
            })}
            {move || type_numerique(&type_question.get()).then(|| view! {
                <ChampTexte id="frm-q-min" libelle="Minimum (facultatif)" valeur=minimum inputmode="decimal"/>
                <ChampTexte id="frm-q-max" libelle="Maximum (facultatif)" valeur=maximum inputmode="decimal"/>
            })}
            {move || matches!(type_question.get().as_str(), "texte_court" | "texte_long").then(|| view! {
                <ChampTexte id="frm-q-longueur" libelle="Longueur maximale (facultative)" valeur=longueur inputmode="numeric"/>
            })}
            {move || (type_question.get() != "information").then(|| view! {
                <Case id="frm-q-obligatoire" libelle="Réponse obligatoire" coche=obligatoire/>
            })}
            <Selection
                id="frm-q-sensibilite"
                libelle="Sensibilité de la donnée"
                valeur=sensibilite
                options=vec![
                    ("C0".to_string(), "Courante".to_string()),
                    ("C1".to_string(), "Personnelle".to_string()),
                    ("C2".to_string(), "Sensible (réservée à la direction)".to_string()),
                ]
                aide="Les données de santé ou de handicap sont refusées dans un formulaire ordinaire.".to_string()
            />
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la question"</Bouton>
        </form>
    }
}

/// Condition d'affichage : « afficher la question B seulement si la réponse à A est (ou n'est pas) cette option ».
#[component]
fn AjouterCondition(id: Uuid, questions: Vec<FrmQuestionDto>, ecriture: Ecriture) -> impl IntoView {
    let cible = RwSignal::new(String::new());
    let depend = RwSignal::new(String::new());
    let option = RwSignal::new(String::new());
    let operateur = RwSignal::new("egal".to_string());
    let erreur = RwSignal::new(None::<String>);
    let pour_cible: Vec<(String, String)> =
        std::iter::once((String::new(), "— Choisir —".to_string()))
            .chain(
                questions
                    .iter()
                    .map(|q| (q.id.to_string(), q.libelle.clone())),
            )
            .collect();
    let pour_depend: Vec<(String, String)> =
        std::iter::once((String::new(), "— Choisir —".to_string()))
            .chain(
                questions
                    .iter()
                    .filter(|q| type_a_condition(&q.type_question))
                    .map(|q| (q.id.to_string(), q.libelle.clone())),
            )
            .collect();
    let qs = questions.clone();
    view! {
        <form class="frm-ajout" on:submit=move |ev| {
            ev.prevent_default();
            let (c, d, o) = (
                Uuid::parse_str(cible.get_untracked().trim()),
                Uuid::parse_str(depend.get_untracked().trim()),
                Uuid::parse_str(option.get_untracked().trim()),
            );
            match (c, d, o) {
                (Ok(question_id), Ok(depend_de_question_id), Ok(option_id)) => {
                    erreur.set(None);
                    let body = NouvelleConditionBody {
                        question_id,
                        depend_de_question_id,
                        option_id,
                        operateur: operateur.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        session::client().frm_ajouter_condition(id, &body).await?;
                        Ok("Condition d'affichage ajoutée.".to_string())
                    });
                }
                _ => erreur.set(Some("Choisissez la question, celle dont elle dépend et l'option.".into())),
            }
        }>
            <h3 class="vs-section-titre">"Ajouter une condition d'affichage"</h3>
            <p class="texte-attenue">"Une question ne peut dépendre que d'une question placée avant elle."</p>
            <Selection id="frm-c-cible" libelle="Question à afficher" valeur=cible options=pour_cible/>
            <Selection id="frm-c-depend" libelle="… selon la question" valeur=depend options=pour_depend/>
            {move || {
                let d = depend.get();
                let opts: Vec<(String, String)> = std::iter::once((String::new(), "— Choisir —".to_string()))
                    .chain(
                        qs.iter()
                            .filter(|q| q.id.to_string() == d)
                            .flat_map(|q| q.options.iter().map(|o| (o.id.to_string(), o.libelle.clone()))),
                    )
                    .collect();
                view! { <Selection id="frm-c-option" libelle="Option" valeur=option options=opts/> }
            }}
            <Selection
                id="frm-c-operateur"
                libelle="Afficher quand la réponse"
                valeur=operateur
                options=vec![
                    ("egal".to_string(), "est cette option".to_string()),
                    ("different".to_string(), "n'est pas cette option".to_string()),
                ]
            />
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter la condition"</Bouton>
        </form>
    }
}

/// Audience en lignes (inclure ou exclure l'établissement ou des classes). Le serveur ne relit pas les lignes déjà
/// enregistrées : celles saisies ici remplacent les précédentes. Aperçu en nombres seulement, jamais de noms.
#[component]
pub fn Audience(
    id: Uuid,
    modifiable: bool,
    apercu: LocalResource<Result<ApercuAudienceFrm, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let lignes = RwSignal::new(Vec::<(CritereFrm, String)>::new());
    let mode = RwSignal::new("inclure".to_string());
    let type_critere = RwSignal::new("etablissement".to_string());
    let classe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section class="ra-section" aria-labelledby="frm-audience">
            <h2 id="frm-audience" class="vs-section-titre">"Destinataires"</h2>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement de l'aperçu…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) | Some(Err(ApiError::Interdit(_))) => {
                    view! { <p class="texte-attenue">"L'aperçu des destinataires est réservé à l'auteur et aux co-auteurs."</p> }.into_any()
                }
                Some(Err(_)) if !modifiable => {
                    view! { <p class="texte-attenue">"L'aperçu des destinataires n'est plus disponible pour ce formulaire."</p> }.into_any()
                }
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/>
                }
                .into_any(),
                Some(Ok(a)) => view! {
                    <p>
                        <Badge libelle=if a.validation_requise { "Validation requise" } else { "Publication directe" }
                            ton=if a.validation_requise { TonEtat::Avertissement } else { TonEtat::Ok }/>
                        " "{phrase_audience(a.total, a.exclus, a.validation_requise)}
                    </p>
                }
                .into_any(),
            }}
            {modifiable.then(|| view! {
                <form class="frm-ajout" on:submit=move |ev| {
                    ev.prevent_default();
                    let m = mode.get_untracked();
                    let t = type_critere.get_untracked();
                    if t == "classe" {
                        match (Uuid::parse_str(classe.get_untracked().trim()), classes.get_untracked()) {
                            (Ok(cid), Some(Ok(l))) => {
                                let nom = l.iter().find(|c| c.id == cid).map(|c| c.libelle.clone()).unwrap_or_default();
                                erreur.set(None);
                                lignes.update(|v| v.push((
                                    CritereFrm { mode: m, type_critere: t, cible_id: Some(cid) },
                                    nom,
                                )));
                            }
                            _ => erreur.set(Some("Choisissez une classe.".into())),
                        }
                    } else {
                        erreur.set(None);
                        lignes.update(|v| v.push((
                            CritereFrm { mode: m, type_critere: t, cible_id: None },
                            String::new(),
                        )));
                    }
                }>
                    <p class="texte-attenue">"Les lignes ci-dessous remplacent l'audience enregistrée. Un professeur ne peut viser que ses classes."</p>
                    <Selection
                        id="frm-a-mode"
                        libelle="Action"
                        valeur=mode
                        options=vec![
                            ("inclure".to_string(), "Inclure".to_string()),
                            ("exclure".to_string(), "Exclure".to_string()),
                        ]
                    />
                    <Selection
                        id="frm-a-type"
                        libelle="Qui ?"
                        valeur=type_critere
                        options=vec![
                            ("etablissement".to_string(), "Tout l'établissement".to_string()),
                            ("classe".to_string(), "Une classe".to_string()),
                        ]
                    />
                    {move || (type_critere.get() == "classe").then(|| match classes.get() {
                        Some(Ok(l)) => {
                            let mut options = vec![(String::new(), "— Choisir une classe —".to_string())];
                            options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                            view! { <Selection id="frm-a-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
                        }
                        _ => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                    })}
                    {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    <Bouton variante=Variante::Secondaire soumettre=true>"Ajouter la ligne"</Bouton>
                </form>
                <ul class="jvs-liste">
                    {move || lignes.get().into_iter().enumerate().map(|(i, (c, nom))| {
                        let cible = Some(nom.as_str()).filter(|n| !n.is_empty());
                        let texte = libelle_critere(&c.mode, &c.type_critere, cible);
                        let accessible = format!("Retirer la ligne : {texte}");
                        view! {
                            <li class="jvs-ligne">
                                <span>{texte}</span>
                                <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible=accessible
                                    on_click=Callback::new(move |_| lignes.update(|v| { if i < v.len() { v.remove(i); } }))>
                                    "Retirer"
                                </Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    desactive=Signal::derive(move || lignes.with(Vec::is_empty))
                    on_click=Callback::new(move |_| {
                        let criteres: Vec<CritereFrm> = lignes.get_untracked().into_iter().map(|(c, _)| c).collect();
                        ecriture.lancer(async move {
                            let a = session::client().frm_definir_audience(id, &criteres).await?;
                            Ok(phrase_audience(a.total, a.exclus, a.validation_requise))
                        });
                    })>"Enregistrer l'audience"</Bouton>
            })}
        </section>
    }
}
