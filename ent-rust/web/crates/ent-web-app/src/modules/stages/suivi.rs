//! Suivi pendant le stage : « Suivi des stages » (référent, établissement), la fiche d'un stagiaire (signalements,
//! évaluation par compétences) et la page **publique** du lien du tuteur (`/web/suivi-stage/{jeton}`).
//! Le serveur décide de tous les droits ; les écrans montrent son refus tel quel.

use chrono::{NaiveDate, NaiveTime};
use ent_types::stages::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_en_phrase;

pub fn libelle_signalement(t: &str) -> &'static str {
    match t {
        "presence_ok" => "Tout va bien",
        "absence" => "Absence",
        "retard" => "Retard",
        "incident" => "Incident",
        "aide" => "Demande d'aide",
        "protege" => "Signalement protégé",
        _ => "Signalement",
    }
}

pub fn libelle_evaluation(e: Option<&str>) -> &'static str {
    match e {
        Some("demandee") => "Évaluation demandée au tuteur",
        Some("proposee") => "Avis du tuteur à valider",
        Some("validee") => "Évaluation validée",
        _ => "Évaluation à demander",
    }
}

fn periode(du: Option<NaiveDate>, au: Option<NaiveDate>) -> String {
    match (du, au) {
        (Some(d), Some(a)) => format!("Du {} au {}", date_en_phrase(d), date_en_phrase(a)),
        _ => "Dates à préciser".to_string(),
    }
}

fn qui(auteur: &str) -> &'static str {
    match auteur {
        "tuteur" => "tuteur",
        "eleve" => "élève",
        "responsable" => "responsable",
        _ => "référent",
    }
}

#[component]
fn LigneSignalement(s: SignalementStageDto, children: Children) -> impl IntoView {
    let ton = match s.etat.as_str() {
        "traite" => TonEtat::Neutre,
        _ => TonEtat::Mal,
    };
    let quand = match s.heure {
        Some(h) => format!("{} à {}", date_en_phrase(s.jour), h.format("%H:%M")),
        None => date_en_phrase(s.jour),
    };
    view! {
        <li class="stg-carte">
            <Badge libelle=libelle_signalement(&s.type_signalement).to_string() ton=ton/>" "
            <span>{format!("{quand} · signalé par le {}", qui(&s.auteur))}</span>
            {s.motif.clone().map(|m| view! { <p>{m}</p> })}
            {s.traite_note.clone().map(|n| view! { <p class="texte-attenue">{format!("Fait : {n}")}</p> })}
            {children()}
        </li>
    }
}

/// Le choix d'un niveau pour chaque compétence ; `depart` donne la valeur affichée à l'ouverture.
fn choix_niveaux(
    prefixe: &'static str,
    lignes: &[LigneEvaluationStageDto],
    depart: impl Fn(&LigneEvaluationStageDto) -> Option<String>,
) -> (Vec<(Uuid, RwSignal<String>)>, AnyView) {
    let valeurs: Vec<(Uuid, RwSignal<String>)> = lignes
        .iter()
        .map(|l| (l.element_id, RwSignal::new(depart(l).unwrap_or_default())))
        .collect();
    let champs = lignes
        .iter()
        .zip(valeurs.iter())
        .map(|(l, (_, v))| {
            let mut options = vec![(String::new(), "Non observé".to_string())];
            options.extend(l.echelle.iter().map(|n| (n.code.clone(), n.libelle.clone())));
            view! {
                <Selection id=format!("{prefixe}-{}", l.element_id) libelle=format!("{} · {}", l.code, l.libelle)
                    valeur=*v options=options/>
            }
        })
        .collect_view()
        .into_any();
    (valeurs, champs)
}

fn niveaux_choisis(v: &[(Uuid, RwSignal<String>)]) -> Vec<NiveauStageBody> {
    v.iter()
        .filter_map(|(id, s)| {
            let n = s.get_untracked();
            (!n.is_empty()).then_some(NiveauStageBody {
                element_id: *id,
                niveau: n,
            })
        })
        .collect()
}

// ───────────────────────── Liste ─────────────────────────

#[component]
pub fn PageSuivis() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_suivis().await });
    view! {
        <Title text="Suivi des stages"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Suivi des stages".to_string()
            sous_titre="Les stagiaires que vous suivez : signalements et évaluation.".to_string()
        />
        <div class="stg-actions">
            <LienBouton href="/web/stages/visites" variante=Variante::Secondaire>"Visites à faire"</LienBouton>
            <LienBouton href="/web/stages/semaines" variante=Variante::Secondaire>"Semaines de stage"</LienBouton>
            <LienBouton href="/web/stages/college" variante=Variante::Secondaire>"Qui a trouvé, immersions"</LienBouton>
        </div>
        <super::incidents::AlertesIntrouvables/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des stagiaires…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun stage à suivre" message="Les stages signés dont vous êtes référent apparaîtront ici."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|s| {
                        let lien = format!("/web/stages/suivis/{}", s.stage_id);
                        view! {
                            <li class="stg-carte">
                                <strong>{s.eleve.clone()}</strong>{format!(" · {}", s.organisme)}" "
                                {(s.a_traiter > 0).then(|| view! {
                                    <Badge libelle=format!("{} à traiter", s.a_traiter) ton=TonEtat::Mal/>
                                })}
                                <p class="texte-attenue">
                                    {format!("{} · {}", periode(s.du, s.au), libelle_evaluation(s.evaluation.as_deref()))}
                                </p>
                                <LienBouton href=lien variante=Variante::Secondaire>"Ouvrir le suivi"</LienBouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ───────────────────────── Fiche d'un stagiaire ─────────────────────────

#[component]
pub fn PageSuivi() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fiche = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client()
                    .stages_suivi(id)
                    .await
                    .map(|s| Some((id, s))),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Suivi d'un stage"/>
        <RetourEcriture ecriture=ecriture/>
        <div class="stg-actions">
            <LienBouton href="/web/stages/suivis" variante=Variante::Secondaire>"Retour au suivi"</LienBouton>
        </div>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <EtatVide titre="Stage introuvable" message="Ce lien ne désigne aucun stage."/> }.into_any(),
            Some(Ok(Some((id, s)))) => view! { <Fiche id=id s=s ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(id: Uuid, s: SuiviStageDto, ecriture: Ecriture) -> impl IntoView {
    let envoyer = move |_| {
        ecriture.lancer(async move {
            session::client().stages_envoyer_lien_tuteur(id).await?;
            Ok("Lien envoyé au tuteur.".to_string())
        });
    };
    let tuteur = match (s.tuteur_nom.clone(), s.tuteur_email.clone()) {
        (Some(n), Some(e)) => format!("Tuteur : {n} ({e})"),
        (Some(n), None) => format!("Tuteur : {n}, sans adresse électronique"),
        _ => "Aucun tuteur sur le dossier".to_string(),
    };
    let envoi = match s.lien_envoye_le {
        Some(d) => format!("Lien envoyé le {}.", date_en_phrase(d)),
        None => "Le tuteur n'a pas de lien en cours de validité.".to_string(),
    };
    let peut_suivre = s.peut_suivre;
    let peut_valider = s.peut_valider;
    view! {
        <h1>{s.eleve.clone()}</h1>
        <p>{format!("{} · {}", s.organisme, periode(s.du, s.au))}</p>
        {peut_valider.then(|| view! { <super::abri::SectionAbri id=id ecriture=ecriture/> })}
        <section class="stg-groupe" aria-labelledby="stg-h-tuteur">
            <h2 id="stg-h-tuteur">"Tuteur en entreprise"</h2>
            <p>{tuteur}</p>
            <p class="texte-attenue">{envoi}</p>
            {peut_suivre.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
                    "Envoyer un nouveau lien"
                </Bouton>
            })}
        </section>
        <section class="stg-groupe" aria-labelledby="stg-h-signalements">
            <h2 id="stg-h-signalements">"Signalements"</h2>
            {s.signalements.is_empty().then(|| view! { <p class="texte-attenue">"Aucun signalement."</p> })}
            <ul class="stg-liste">
                {s.signalements.iter().map(|g| {
                    let ouvert = g.etat == "a_traiter" && (peut_suivre || peut_valider);
                    let sid = g.id;
                    view! {
                        <LigneSignalement s=g.clone()>
                            {ouvert.then(|| view! { <Traitement id=id signalement=sid ecriture=ecriture/> })}
                        </LigneSignalement>
                    }
                }).collect_view()}
            </ul>
        </section>
        <section class="stg-groupe" aria-labelledby="stg-h-eval">
            <h2 id="stg-h-eval">"Évaluation de la période en entreprise"</h2>
            <p>{libelle_evaluation(s.evaluation.as_ref().map(|e| e.etat.as_str()))}</p>
            {match s.evaluation.clone() {
                None => peut_suivre.then(|| view! { <Demande id=id ecriture=ecriture/> }.into_any()),
                Some(e) => {
                    let redemander = e.etat == "demandee" && peut_suivre;
                    Some(view! {
                        <Validation id=id e=e peut=peut_valider ecriture=ecriture/>
                        {redemander.then(|| view! { <Demande id=id ecriture=ecriture/> })}
                    }.into_any())
                }
            }}
        </section>
        {peut_valider.then(|| view! { <NoteProposee id=id ecriture=ecriture/> })}
        <super::attestation::SectionAttestation id=id ecriture=ecriture/>
        <super::incidents::Incidents id=id ecriture=ecriture/>
        <super::visites::SectionVisites id=id ecriture=ecriture/>
    }
}

/// Note certificative proposée au professeur : elle se lit, elle ne s'inscrit pas d'elle-même dans les notes.
#[component]
fn NoteProposee(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let note = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let courante =
        LocalResource::new(move || async move { session::client().stages_note_proposee(id).await });
    Effect::new(move |_| {
        if let Some(Ok(Some(n))) = courante.get() {
            note.set(format!("{n}"));
        }
    });
    let proposer = move |_| {
        let saisie = note.get_untracked().trim().replace(',', ".");
        let valeur = if saisie.is_empty() {
            None
        } else {
            match saisie.parse::<f64>() {
                Ok(n) if (0.0..=20.0).contains(&n) => Some(n),
                _ => return erreur.set(Some("La note va de 0 à 20.".into())),
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().stages_note_proposer(id, valeur).await?;
            Ok("Proposition enregistrée.".to_string())
        });
    };
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-note">
            <h2 id="stg-h-note">"Note proposée au professeur"</h2>
            <ChampTexte id="stg-note" libelle="Note sur 20 (vide pour retirer)" valeur=note erreur=erreur/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(proposer)>"Proposer"</Bouton>
        </section>
    }
}

#[component]
fn Traitement(id: Uuid, signalement: Uuid, ecriture: Ecriture) -> impl IntoView {
    let note = RwSignal::new(String::new());
    let traiter = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_traiter_signalement(
                    id,
                    signalement,
                    &TraiterSignalementStageBody {
                        note: note.get_untracked(),
                    },
                )
                .await?;
            Ok("Signalement traité.".to_string())
        });
    };
    view! {
        <ChampTexte id=format!("stg-note-{signalement}") libelle="Ce qui a été fait" valeur=note/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(traiter)>"Marquer comme traité"</Bouton>
    }
}

/// Choisir les compétences à faire évaluer. Chargées à la demande : la liste peut être longue.
#[component]
fn Demande(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            "Choisir les compétences à évaluer"
        </Bouton>
        {move || ouvert.get().then(|| view! { <Choix id=id ecriture=ecriture/> })}
    }
}

#[component]
fn Choix(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let refs =
        LocalResource::new(move || async move { session::client().stages_competences(id).await });
    view! {
        {move || match refs.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des compétences…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <Alerte niveau=Niveau::Info titre="Aucun référentiel publié. Publiez celui du diplôme dans Compétences."/>
            }.into_any(),
            Some(Ok(l)) => {
                let cases: Vec<(Uuid, RwSignal<bool>)> = l
                    .iter()
                    .flat_map(|r| r.elements.iter().map(|e| (e.id, RwSignal::new(false))))
                    .collect();
                let cases = StoredValue::new(cases);
                let demander = move |_| {
                    let elements: Vec<Uuid> = cases.with_value(|c| {
                        c.iter().filter(|(_, s)| s.get_untracked()).map(|(i, _)| *i).collect()
                    });
                    ecriture.lancer(async move {
                        session::client()
                            .stages_demander_evaluation(id, &DemanderEvaluationStageBody { elements })
                            .await?;
                        Ok("Demande envoyée au tuteur.".to_string())
                    });
                };
                view! {
                    {l.into_iter().map(|r| view! {
                        <fieldset class="stg-groupe">
                            <legend>{r.libelle.clone()}</legend>
                            {r.elements.into_iter().map(|e| {
                                let coche = cases.with_value(|c| c.iter().find(|(i, _)| *i == e.id).map(|x| x.1));
                                coche.map(|coche| view! {
                                    <Case id=format!("stg-comp-{}", e.id) libelle=format!("{} · {}", e.code, e.libelle) coche=coche/>
                                })
                            }).collect_view()}
                        </fieldset>
                    }).collect_view()}
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Envoyer au tuteur"</Bouton>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Validation(id: Uuid, e: EvaluationStageDto, peut: bool, ecriture: Ecriture) -> impl IntoView {
    let validee = e.etat == "validee";
    let avis = e.commentaire_tuteur.clone();
    if validee || !peut {
        return view! {
            <ul class="stg-liste">
                {e.lignes.iter().map(|l| {
                    let libelle = |c: &Option<String>| c.as_ref()
                        .and_then(|c| l.echelle.iter().find(|n| &n.code == c))
                        .map(|n| n.libelle.clone())
                        .unwrap_or_else(|| "non observé".to_string());
                    let texte = if validee {
                        format!("Retenu : {} (tuteur : {})", libelle(&l.niveau_valide), libelle(&l.niveau_tuteur))
                    } else {
                        format!("Tuteur : {}", libelle(&l.niveau_tuteur))
                    };
                    view! { <li class="stg-carte"><strong>{format!("{} · {}", l.code, l.libelle)}</strong><p>{texte}</p></li> }
                }).collect_view()}
            </ul>
            {avis.map(|a| view! { <p>{format!("Commentaire du tuteur : {a}")}</p> })}
            {e.bilan_referent.clone().map(|a| view! { <p>{format!("Bilan du référent : {a}")}</p> })}
        }
        .into_any();
    }
    // La validation part de la proposition du tuteur, corrigeable.
    let (valeurs, champs) = choix_niveaux("stg-val", &e.lignes, |l| l.niveau_tuteur.clone());
    let valeurs = StoredValue::new(valeurs);
    let bilan = RwSignal::new(String::new());
    let valider = move |_| {
        let niveaux = valeurs.with_value(|v| niveaux_choisis(v));
        ecriture.lancer(async move {
            session::client()
                .stages_valider_evaluation(
                    id,
                    &EvaluerStageBody {
                        niveaux,
                        commentaire: Some(bilan.get_untracked()),
                    },
                )
                .await?;
            Ok("Évaluation validée et portée au suivi des compétences.".to_string())
        });
    };
    view! {
        {avis.map(|a| view! { <p>{format!("Commentaire du tuteur : {a}")}</p> })}
        {champs}
        <ZoneTexte id="stg-bilan" libelle="Bilan avec le tuteur" valeur=bilan/>
        <Alerte niveau=Niveau::Info titre="Une évaluation validée ne se modifie plus. Les positionnements s'ajoutent au suivi des compétences de l'élève."/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Valider l'évaluation"</Bouton>
    }
    .into_any()
}

// ───────────────────────── Lien du tuteur (public) ─────────────────────────

#[component]
pub fn PageLienTuteur() -> impl IntoView {
    let params = use_params_map();
    let requete = use_query_map();
    let jeton = StoredValue::new(params.read_untracked().get("jeton").unwrap_or_default());
    let etab = StoredValue::new(
        requete
            .read_untracked()
            .get("e")
            .and_then(|e| Uuid::parse_str(&e).ok()),
    );
    let page = LocalResource::new(move || async move {
        session::client_public()
            .stages_lien_tuteur(&jeton.get_value(), etab.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| page.refetch()));
    view! {
        <Title text="Suivi d'un stagiaire"/>
        <main class="stg-lien">
            <h1>"Votre stagiaire"</h1>
            <RetourEcriture ecriture=ecriture/>
            {move || match page.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <p>"Ce lien n'est pas valable ou a expiré. Demandez à l'établissement de vous en renvoyer un."</p>
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/>
                }.into_any(),
                Some(Ok(p)) => view! { <Tuteur p=p jeton=jeton etab=etab ecriture=ecriture/> }.into_any(),
            }}
        </main>
    }
}

fn corps_signalement(t: &str, jour: &str, heure: &str, motif: String) -> SignalerStageBody {
    SignalerStageBody {
        type_signalement: t.to_string(),
        jour: NaiveDate::parse_from_str(jour, "%Y-%m-%d").ok(),
        heure: NaiveTime::parse_from_str(heure, "%H:%M").ok(),
        motif: Some(motif).filter(|m| !m.trim().is_empty()),
    }
}

#[component]
fn Tuteur(
    p: LienTuteurDto,
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let quoi = RwSignal::new("absence".to_string());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let envoyer = move |t: String| {
        let b = corps_signalement(
            &t,
            &jour.get_untracked(),
            &heure.get_untracked(),
            motif.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client_public()
                .stages_lien_signaler(&jeton.get_value(), etab.get_value(), &b)
                .await?;
            Ok("Merci, l'établissement est prévenu.".to_string())
        });
    };
    let tout_va_bien = move |_| {
        ecriture.lancer(async move {
            session::client_public()
                .stages_lien_signaler(
                    &jeton.get_value(),
                    etab.get_value(),
                    &corps_signalement("presence_ok", "", "", String::new()),
                )
                .await?;
            Ok("Merci, c'est noté.".to_string())
        });
    };
    let referent = match (p.referent.clone(), p.referent_email.clone()) {
        (Some(n), Some(e)) => Some(format!("Votre interlocuteur au lycée : {n} ({e})")),
        (Some(n), None) => Some(format!("Votre interlocuteur au lycée : {n}")),
        _ => None,
    };
    view! {
        <p>{p.etablissement.clone()}</p>
        <p>{format!("{} chez {}. {}.", p.eleve, p.organisme, periode(p.du, p.au))}</p>
        {referent.map(|r| view! { <p>{r}</p> })}
        <section class="stg-groupe" aria-labelledby="stg-t-signaler">
            <h2 id="stg-t-signaler">"Nous prévenir"</h2>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(tout_va_bien)>
                "Tout va bien aujourd'hui"
            </Bouton>
            <Selection id="stg-t-quoi" libelle="Signaler" valeur=quoi options=vec![
                ("absence".to_string(), "Une absence".to_string()),
                ("retard".to_string(), "Un retard".to_string()),
                ("incident".to_string(), "Un incident (comportement, sécurité)".to_string()),
            ]/>
            <ChampTexte id="stg-t-jour" libelle="Jour (aujourd'hui si vide)" valeur=jour genre="date"/>
            <ChampTexte id="stg-t-heure" libelle="Heure d'arrivée (pour un retard)" valeur=heure genre="time"/>
            <ZoneTexte id="stg-t-motif" libelle="Précisions (obligatoires pour un incident)" valeur=motif/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| envoyer(quoi.get_untracked()))>
                "Envoyer"
            </Bouton>
        </section>
        {(!p.mes_signalements.is_empty()).then(|| view! {
            <section class="stg-groupe" aria-labelledby="stg-t-envoyes">
                <h2 id="stg-t-envoyes">"Ce que vous avez signalé"</h2>
                <ul class="stg-liste">
                    {p.mes_signalements.iter().map(|s| view! {
                        <LigneSignalement s=s.clone()><span></span></LigneSignalement>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {p.evaluation.clone().map(|e| view! { <Avis e=e jeton=jeton etab=etab ecriture=ecriture/> })}
        <super::attestation::TuteurAttestation jeton=jeton etab=etab ecriture=ecriture/>
    }
}

#[component]
fn Avis(
    e: EvaluationStageDto,
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    if e.etat == "validee" {
        return view! { <Alerte niveau=Niveau::Info titre="L'évaluation a été validée par l'établissement. Merci."/> }.into_any();
    }
    let (valeurs, champs) = choix_niveaux("stg-t", &e.lignes, |l| l.niveau_tuteur.clone());
    let valeurs = StoredValue::new(valeurs);
    let commentaire = RwSignal::new(e.commentaire_tuteur.clone().unwrap_or_default());
    let envoyer = move |_| {
        let niveaux = valeurs.with_value(|v| niveaux_choisis(v));
        ecriture.lancer(async move {
            session::client_public()
                .stages_lien_evaluer(
                    &jeton.get_value(),
                    etab.get_value(),
                    &EvaluerStageBody {
                        niveaux,
                        commentaire: Some(commentaire.get_untracked()),
                    },
                )
                .await?;
            Ok(
                "Votre avis est envoyé. Vous pouvez encore le corriger avant sa validation."
                    .to_string(),
            )
        });
    };
    view! {
        <section class="stg-groupe" aria-labelledby="stg-t-avis">
            <h2 id="stg-t-avis">"Votre avis sur ses compétences"</h2>
            <p class="texte-attenue">"Ce n'est pas une note. Laissez « Non observé » ce que vous n'avez pas vu."</p>
            {champs}
            <ZoneTexte id="stg-t-com" libelle="Commentaire" valeur=commentaire/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer mon avis"</Bouton>
        </section>
    }
    .into_any()
}
