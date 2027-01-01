//! Écran C10 « Exercices en ligne » (`/web/cahier/exercices/:travail`, élève) : les exercices à correction automatique joints à
//! un travail, la passation (réponses enregistrées au fil de l'eau, minuteur, remise) et la correction **telle que le serveur la
//! sert** (R-C31 : jamais avant l'heure permise). Le serveur décide de tout : public du travail, tentatives, durée accordée
//! (majoration comprise, sans motif), correction, appareil qui a la main (CC-67). Un score est une **proposition**, pas une note
//! (R-C20). Famille et personnels : le serveur refuse, l'écran le dit.
//!
//! Une seule tentative ouverte à la fois : commencer sur un second appareil **reprend** la même tentative (jeton d'appareil tiré
//! au hasard dans le navigateur, jamais stocké) ; l'ancien appareil reçoit un refus à l'enregistrement et le dit.

use std::time::Duration;

use ent_web_api::cahier_c10_types::{
    CorrectionQuestionDto, ElementBody, ElementDto, ExerciceEleveDto, QuestionSujetDto,
    ReponseBody, TentativeEleveDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, EnTetePage, EtatVide, LienBouton, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::gestionnaire_echec;
use super::modele_c10::{
    action_exercice, aide_type, choix_initiaux, corrige_texte, elements_association,
    elements_choix, elements_ordre, elements_texte, elements_trous, libelle_type, minuteur,
    nb_repondues, options_positions, paires_initiales, phrase_correction, phrase_tentatives,
    phrase_terminee_par, points_texte, positions_initiales, raison_indisponible, score_texte,
    seuil_annonce, texte_initial, ton_minuteur, ton_verdict, trous_initiaux, verdict,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{reconnexion, session};

pub const ADRESSE_EXERCICES: &str = "/web/cahier/exercices";

/// Jeton d'appareil : 16 octets tirés au hasard par le navigateur (version 4), gardés en mémoire pour la durée de la tentative.
fn nouvel_appareil() -> Uuid {
    #[cfg(target_arch = "wasm32")]
    {
        let mut o = [0u8; 16];
        let ok = web_sys::window()
            .and_then(|w| w.crypto().ok())
            .map(|c| c.get_random_values_with_u8_array(&mut o).is_ok())
            .unwrap_or(false);
        if ok {
            o[6] = (o[6] & 0x0f) | 0x40;
            o[8] = (o[8] & 0x3f) | 0x80;
            return Uuid::from_bytes(o);
        }
    }
    Uuid::from_u128(1)
}

#[component]
pub fn PageExercices() -> impl IntoView {
    let params = use_params_map();
    let travail = Memo::new(move |_| {
        params
            .with(|p| p.get("travail"))
            .and_then(|s| s.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Exercices en ligne"/>
        {move || match travail.get() {
            None => view! { <EtatVide titre="Travail introuvable" message="L'adresse de cette page est incorrecte."/> }.into_any(),
            Some(t) => view! { <Exercices travail=t/> }.into_any(),
        }}
    }
}

/// Lien « Exercices en ligne » affiché sur la page d'un travail **si** le serveur y joint des exercices pour cet élève.
#[component]
pub fn LienExercices(travail: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().c10_passation(travail).await });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let n = l.len();
                view! {
                    <section class="cdt-exercices-lien" aria-label="Exercices en ligne">
                        <p>{format!("Ce travail comporte {n} exercice{} à correction automatique.", if n > 1 { "s" } else { "" })}</p>
                        <LienBouton href=format!("{ADRESSE_EXERCICES}/{travail}") variante=Variante::Primaire>"Faire les exercices"</LienBouton>
                    </section>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Exercices(travail: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().c10_passation(travail).await });
    let courante = RwSignal::new(None::<(TentativeEleveDto, Uuid)>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let demarrer = Callback::new(move |exercice: Uuid| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        erreur.set(None);
        let appareil = nouvel_appareil();
        let echec = gestionnaire_echec(erreur);
        spawn_local(async move {
            match session::client()
                .c10_commencer(travail, exercice, appareil)
                .await
            {
                Ok(t) => courante.set(Some((t, appareil))),
                Err(e) => echec.run(e),
            }
            en_cours.set(false);
        });
    });
    let quitter = Callback::new(move |_| {
        courante.set(None);
        liste.refetch();
    });
    view! {
        {move || courante.get().map(|(t, a)| view! { <Tentative t=t appareil=a on_quitter=quitter/> })}
        {move || courante.with(Option::is_none).then(|| view! {
            <EnTetePage
                surtitre="Cahier de textes".to_string()
                titre="Exercices en ligne".to_string()
                sous_titre="Vos réponses sont enregistrées au fur et à mesure. Le score affiché est une proposition, pas une note.".to_string()
            />
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des exercices…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun exercice" message="Aucun exercice en ligne n'est joint à ce travail pour vous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="cdt-exercices-liste">
                        {l.into_iter().map(|e| view! { <CarteExercice e=e demarrer=demarrer en_cours=en_cours/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        })}
    }
}

#[component]
fn CarteExercice(
    e: ExerciceEleveDto,
    demarrer: Callback<Uuid>,
    en_cours: RwSignal<bool>,
) -> impl IntoView {
    let id = e.exercice_id;
    let action = action_exercice(&e);
    let raison = action.is_none().then(|| raison_indisponible(&e));
    let titre = e.titre.clone();
    let details = format!(
        "{} question{} · barème {} · {}",
        e.nb_questions,
        if e.nb_questions > 1 { "s" } else { "" },
        points_texte(e.bareme),
        phrase_tentatives(&e)
    );
    let duree = e
        .duree_accordee_min
        .map(|d| format!("Durée accordée : {d} minutes."));
    let dernier = e
        .dernier_score
        .map(|s| format!("Dernier score proposé : {}.", score_texte(s, e.bareme)));
    view! {
        <li class="cdt-exercice-carte">
            <h2 class="cdt-exercice-titre">{titre.clone()}</h2>
            {(!e.consigne.trim().is_empty()).then(|| view! { <p>{e.consigne.clone()}</p> })}
            <p class="texte-attenue">{details}</p>
            <p class="texte-attenue">{phrase_correction(&e.correction)}</p>
            {duree.map(|d| view! { <p class="texte-attenue">{d}</p> })}
            {dernier.map(|d| view! { <p>{d}</p> })}
            {raison.map(|r| view! { <p class="texte-attenue">{r}</p> })}
            {action.map(|(libelle, _)| view! {
                <Bouton variante=Variante::Primaire en_cours=en_cours libelle_accessible=format!("{libelle} : {titre}")
                    on_click=Callback::new(move |_| demarrer.run(id))>{libelle}</Bouton>
            })}
        </li>
    }
}

// ───────────────────────────── passation ─────────────────────────────

/// Ce que chaque question partage avec la tentative (tous les champs sont `Copy`).
#[derive(Clone, Copy)]
struct Ctx {
    tentative: Uuid,
    appareil: Uuid,
    termine: Memo<bool>,
    comptes: RwSignal<Vec<(Uuid, usize)>>,
    corrections: RwSignal<Vec<CorrectionQuestionDto>>,
    en_vol: RwSignal<usize>,
    annonce: RwSignal<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum EtatSauve {
    Neuf,
    EnCours,
    Enregistre,
    Echec(String),
}

/// État d'enregistrement d'une question : une écriture à la fois, la dernière saisie passe en dernier.
#[derive(Clone, Copy)]
struct Sauve {
    etat: RwSignal<EtatSauve>,
    en_vol: RwSignal<bool>,
    attente: RwSignal<Option<Vec<ElementBody>>>,
}

fn enregistrer(ctx: Ctx, question: Uuid, s: Sauve, elements: Vec<ElementBody>) {
    if s.en_vol.get_untracked() {
        s.attente.set(Some(elements));
        return;
    }
    s.en_vol.set(true);
    ctx.en_vol.update(|n| *n += 1);
    s.etat.set(EtatSauve::EnCours);
    spawn_local(async move {
        let mut courant = elements;
        loop {
            let nb = courant
                .iter()
                .filter(|e| e.choix_id.is_some() || e.valeur.is_some())
                .count();
            let corps = ReponseBody {
                appareil: ctx.appareil,
                elements: courant,
            };
            match session::client()
                .c10_repondre(ctx.tentative, question, &corps)
                .await
            {
                Ok(r) => {
                    s.etat.set(EtatSauve::Enregistre);
                    ctx.comptes.update(|c| {
                        c.retain(|(q, _)| *q != question);
                        c.push((question, nb));
                    });
                    if let Some(corr) = r.correction {
                        ctx.annonce.set(verdict(&corr));
                        ctx.corrections.update(|l| {
                            l.retain(|x| x.question_id != corr.question_id);
                            l.push(corr);
                        });
                    }
                }
                Err(ApiError::NonConnecte) => {
                    reconnexion::signaler_session_perdue();
                    s.etat.set(EtatSauve::Echec(
                        reconnexion::MESSAGE_SESSION_EXPIREE.into(),
                    ));
                    break;
                }
                Err(e) => {
                    s.etat.set(EtatSauve::Echec(format!(
                        "{} Rechargez la page pour reprendre la tentative.",
                        e.message_utilisateur()
                    )));
                    break;
                }
            }
            match s.attente.get_untracked() {
                Some(suivant) => {
                    s.attente.set(None);
                    courant = suivant;
                }
                None => break,
            }
        }
        s.attente.set(None);
        s.en_vol.set(false);
        ctx.en_vol.update(|n| *n = n.saturating_sub(1));
    });
}

#[component]
fn Tentative(t: TentativeEleveDto, appareil: Uuid, on_quitter: Callback<()>) -> impl IntoView {
    let id = t.id;
    let bareme = t.bareme;
    let mode = t.correction.clone();
    let questions = t.questions.clone();
    let reponses = t.reponses.clone();
    let tentative = RwSignal::new(t.clone());
    let termine = Memo::new(move |_| tentative.with(|x| x.terminee_le.is_some()));
    let comptes = RwSignal::new(
        t.reponses
            .iter()
            .map(|r| (r.question_id, r.elements.len()))
            .collect::<Vec<_>>(),
    );
    let corrections = RwSignal::new(t.corrections.clone());
    let en_vol = RwSignal::new(0usize);
    let annonce = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let restantes = RwSignal::new(t.secondes_restantes);
    let ctx = Ctx {
        tentative: id,
        appareil,
        termine,
        comptes,
        corrections,
        en_vol,
        annonce,
    };
    let total = questions.len();
    let ids: StoredValue<Vec<QuestionSujetDto>> = StoredValue::new(questions.clone());
    let repondues = Memo::new(move |_| {
        let c = comptes.get();
        ids.with_value(|q| nb_repondues(q, &c))
    });

    // Relit la tentative (fin par le temps ou le ramassage : le serveur la clôt et sert la correction permise).
    let relire = Callback::new(move |_: ()| {
        spawn_local(async move {
            if let Ok(nouvelle) = session::client().c10_tentative(id).await {
                corrections.set(nouvelle.corrections.clone());
                tentative.set(nouvelle);
            }
        });
    });

    // Minuteur : le serveur donne les secondes restantes à l'ouverture ; l'écran décompte, le serveur reste juge.
    #[cfg(target_arch = "wasm32")]
    if let Ok(h) = set_interval_with_handle(
        move || {
            // Lectures `try_` : le minuteur peut survivre à un écran chargé directement puis quitté.
            if termine.try_get_untracked() != Some(false) {
                return;
            }
            if let Some(r) = restantes.try_get_untracked().flatten() {
                let r = r - 1;
                restantes.set(Some(r.max(0)));
                if seuil_annonce(r) {
                    annonce.set(format!("Il reste {}.", minuteur(r)));
                }
                if r == 0 {
                    annonce.set("Le temps est écoulé.".to_string());
                    relire.try_run(());
                }
            }
        },
        Duration::from_secs(1),
    ) {
        on_cleanup(move || h.clear());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (Duration::from_secs(1), seuil_annonce(0), relire);

    let en_remise = RwSignal::new(false);
    let terminer = Callback::new(move |_| {
        if en_remise.get_untracked() || en_vol.get_untracked() > 0 {
            return;
        }
        en_remise.set(true);
        erreur.set(None);
        let echec = gestionnaire_echec(erreur);
        spawn_local(async move {
            match session::client().c10_terminer(id, appareil).await {
                Ok(fin) => {
                    corrections.set(fin.corrections.clone());
                    tentative.set(fin);
                    annonce.set("Exercice remis.".to_string());
                }
                Err(e) => echec.run(e),
            }
            en_remise.set(false);
        });
    });
    let message_confirmation = Signal::derive(move || {
        let manque = total.saturating_sub(repondues.get());
        if manque == 0 {
            "Remettre cet exercice ? La remise est définitive.".to_string()
        } else {
            format!(
                "Il reste {manque} question{} sans réponse. Remettre quand même ? La remise est définitive.",
                if manque > 1 { "s" } else { "" }
            )
        }
    });
    let titre = t.titre.clone();
    let consigne = t.consigne.clone();
    let numero = t.numero;
    let sujet = questions.clone();
    view! {
        <EnTetePage
            surtitre=format!("Exercice en ligne · tentative {numero}")
            titre=titre
            sous_titre=consigne
        />
        <Annonce message=Signal::derive(move || annonce.get())/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || (!termine.get()).then(|| view! {
            <div class="cdt-exercice-barre" role="group" aria-label="Avancement">
                <span>{move || format!("{} réponse{} sur {total}", repondues.get(), if repondues.get() > 1 { "s" } else { "" })}</span>
                {move || restantes.get().map(|r| view! {
                    <Badge libelle=format!("Temps restant : {}", minuteur(r)) ton=ton_minuteur(r)/>
                })}
                <span class="texte-attenue">{move || if en_vol.get() > 0 { "Enregistrement…" } else { "Tout est enregistré." }}</span>
            </div>
        })}
        <ol class="cdt-exercice-questions">
            {sujet.into_iter().map(|q| {
                let saisies: Vec<ElementDto> = reponses
                    .iter()
                    .find(|r| r.question_id == q.id)
                    .map(|r| r.elements.clone())
                    .unwrap_or_default();
                view! { <Question q=q saisies=saisies ctx=ctx/> }
            }).collect_view()}
        </ol>
        {move || (!termine.get()).then(|| view! {
            <div class="cdt-exercice-actions">
                <Bouton variante=Variante::Primaire en_cours=en_remise desactive=Signal::derive(move || en_vol.get() > 0)
                    on_click=Callback::new(move |_| confirmer.set(true))>"Remettre mon exercice"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| on_quitter.run(()))>"Continuer plus tard"</Bouton>
            </div>
            <p class="texte-attenue">"« Continuer plus tard » garde vos réponses : vous pourrez reprendre cette tentative."</p>
        })}
        {move || termine.get().then(|| {
            let t = tentative.get();
            view! {
                <section class="cdt-exercice-resultat" aria-labelledby="cdt-resultat">
                    <h2 id="cdt-resultat" class="vs-section-titre">"Résultat"</h2>
                    <p>{phrase_terminee_par(t.terminee_par.as_deref())}</p>
                    {t.score_propose.map(|s| view! {
                        <p><strong>{format!("Score proposé : {}", score_texte(s, bareme))}</strong></p>
                        <p class="texte-attenue">"C'est une proposition : votre professeur décide de ce qui compte pour une note."</p>
                    })}
                    {(corrections.with(Vec::is_empty)).then(|| view! { <p class="texte-attenue">{phrase_correction(&mode)}</p> })}
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| on_quitter.run(()))>"Retour aux exercices"</Bouton>
                </section>
            }
        })}
        <ConfirmationDetaillee
            ouvert=confirmer
            id="cdt-remettre"
            titre="Remettre l'exercice"
            message=message_confirmation
            libelle_confirmer="Remettre"
            on_confirmer=terminer
        />
    }
}

#[component]
fn Question(q: QuestionSujetDto, saisies: Vec<ElementDto>, ctx: Ctx) -> impl IntoView {
    let qid = q.id;
    let sauve = Sauve {
        etat: RwSignal::new(EtatSauve::Neuf),
        en_vol: RwSignal::new(false),
        attente: RwSignal::new(None),
    };
    let fige = Signal::derive(move || {
        ctx.termine.get()
            || ctx
                .corrections
                .with(|c| c.iter().any(|x| x.question_id == qid))
    });
    let envoyer =
        Callback::new(move |elements: Vec<ElementBody>| enregistrer(ctx, qid, sauve, elements));
    let titre = format!(
        "Question {} · {} · {}",
        q.rang,
        libelle_type(&q.type_question),
        points_texte(q.points)
    );
    let aide = aide_type(&q.type_question);
    let enonce = q.enonce.clone();
    let corps = match q.type_question.as_str() {
        "choix_unique" | "vrai_faux" => view! { <ChoixUnique q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        "choix_multiple" => view! { <ChoixMultiple q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        "courte" | "numerique" => view! { <Texte q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        "trous" => view! { <Trous q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        "association" => view! { <Association q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        "ordre" => view! { <Ordre q=q.clone() saisies=saisies fige=fige envoyer=envoyer/> }.into_any(),
        _ => view! { <Alerte niveau=Niveau::Avertissement titre="Ce type de question n'est pas pris en charge sur cet écran."/> }.into_any(),
    };
    let q_corr = q.clone();
    view! {
        <li class="cdt-question" aria-label=titre>
            <h2 class="cdt-question-titre">{titre.clone()}</h2>
            <p class="cdt-question-enonce">{enonce}</p>
            <p class="texte-attenue">{aide}</p>
            {corps}
            {move || match sauve.etat.get() {
                EtatSauve::Neuf => ().into_any(),
                EtatSauve::EnCours => view! { <p class="texte-attenue" aria-hidden="true">"Enregistrement…"</p> }.into_any(),
                EtatSauve::Enregistre => view! { <p class="texte-attenue">"Réponse enregistrée."</p> }.into_any(),
                EtatSauve::Echec(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
            }}
            {move || ctx.corrections.with(|l| l.iter().find(|c| c.question_id == qid).cloned()).map(|c| {
                let lignes = corrige_texte(&q_corr, &c);
                view! {
                    <div class="cdt-question-correction">
                        <Badge libelle=verdict(&c) ton=ton_verdict(&c)/>
                        {lignes.into_iter().map(|l| view! { <p>{l}</p> }).collect_view()}
                    </div>
                }
            })}
        </li>
    }
}

#[component]
fn ChoixUnique(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let choisi = RwSignal::new(choix_initiaux(&saisies));
    let nom = format!("q-{}", q.id);
    view! {
        <fieldset class="ui-champ" disabled=move || fige.get()>
            <legend class="ui-sr">{q.enonce.clone()}</legend>
            {q.choix.iter().enumerate().map(|(k, c)| {
                let (cid, libelle) = (c.id, c.libelle.clone());
                let champ = format!("{nom}-{k}");
                let pour = champ.clone();
                let nom = nom.clone();
                view! {
                    <label class="ui-case" for=pour>
                        <input id=champ type="radio" name=nom
                            prop:checked=move || choisi.with(|s| s.contains(&cid))
                            on:change=move |_| {
                                choisi.set(vec![cid]);
                                envoyer.run(elements_choix(&[cid]));
                            }/>
                        <span>{libelle}</span>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
}

#[component]
fn ChoixMultiple(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let choisis = RwSignal::new(choix_initiaux(&saisies));
    let nom = format!("q-{}", q.id);
    view! {
        <fieldset class="ui-champ" disabled=move || fige.get()>
            <legend class="ui-sr">{q.enonce.clone()}</legend>
            {q.choix.iter().enumerate().map(|(k, c)| {
                let (cid, libelle) = (c.id, c.libelle.clone());
                let champ = format!("{nom}-{k}");
                let pour = champ.clone();
                view! {
                    <label class="ui-case" for=pour>
                        <input id=champ type="checkbox"
                            prop:checked=move || choisis.with(|s| s.contains(&cid))
                            on:change=move |ev| {
                                let coche = event_target_checked(&ev);
                                choisis.update(|s| {
                                    s.retain(|x| *x != cid);
                                    if coche {
                                        s.push(cid);
                                    }
                                });
                                envoyer.run(elements_choix(&choisis.get_untracked()));
                            }/>
                        <span>{libelle}</span>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
}

#[component]
fn Texte(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let valeur = RwSignal::new(texte_initial(&saisies));
    let champ = format!("q-{}", q.id);
    let pour = champ.clone();
    let mode = if q.type_question == "numerique" {
        "decimal"
    } else {
        "text"
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=pour>"Votre réponse"</label>
            <input id=champ type="text" inputmode=mode class="ui-champ__controle" autocomplete="off"
                disabled=move || fige.get()
                prop:value=move || valeur.get()
                on:input=move |ev| valeur.set(event_target_value(&ev))
                on:change=move |_| envoyer.run(elements_texte(&valeur.get_untracked()))/>
        </div>
    }
}

#[component]
fn Trous(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let nb = usize::try_from(q.nb_trous).unwrap_or(0);
    let signaux: Vec<RwSignal<String>> = trous_initiaux(nb, &saisies)
        .into_iter()
        .map(RwSignal::new)
        .collect();
    let signaux = StoredValue::new(signaux);
    let base = format!("q-{}", q.id);
    view! {
        <div class="cdt-trous">
            {signaux.get_value().into_iter().enumerate().map(|(i, s)| {
                let champ = format!("{base}-{i}");
                let pour = champ.clone();
                view! {
                    <div class="ui-champ">
                        <label class="ui-champ__libelle" for=pour>{format!("Trou {}", i + 1)}</label>
                        <input id=champ type="text" class="ui-champ__controle" autocomplete="off"
                            disabled=move || fige.get()
                            prop:value=move || s.get()
                            on:input=move |ev| s.set(event_target_value(&ev))
                            on:change=move |_| {
                                let v: Vec<String> = signaux.get_value().iter().map(|x| x.get_untracked()).collect();
                                envoyer.run(elements_trous(&v));
                            }/>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
fn Association(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let paires = RwSignal::new(paires_initiales(&q, &saisies));
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(q.propositions.iter().map(|p| (p.clone(), p.clone())))
        .collect();
    let base = format!("q-{}", q.id);
    view! {
        <div class="cdt-association">
            {q.choix.iter().enumerate().map(|(k, c)| {
                let champ = format!("{base}-{k}");
                let pour = champ.clone();
                let options = options.clone();
                view! {
                    <div class="ui-champ">
                        <label class="ui-champ__libelle" for=pour>{c.libelle.clone()}</label>
                        <select id=champ class="ui-champ__controle"
                            disabled=move || fige.get()
                            prop:value=move || paires.with(|p| p.get(k).map(|x| x.1.clone()).unwrap_or_default())
                            on:change=move |ev| {
                                let v = event_target_value(&ev);
                                paires.update(|p| if let Some(x) = p.get_mut(k) { x.1 = v; });
                                envoyer.run(elements_association(&paires.get_untracked()));
                            }>
                            {options.into_iter().map(|(v, l)| view! { <option value=v>{l}</option> }).collect_view()}
                        </select>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
fn Ordre(
    q: QuestionSujetDto,
    saisies: Vec<ElementDto>,
    fige: Signal<bool>,
    envoyer: Callback<Vec<ElementBody>>,
) -> impl IntoView {
    let positions = RwSignal::new(positions_initiales(&q, &saisies));
    let alerte = RwSignal::new(None::<String>);
    let n = q.choix.len();
    let base = format!("q-{}", q.id);
    view! {
        <div class="cdt-ordre">
            {q.choix.iter().enumerate().map(|(k, c)| {
                let champ = format!("{base}-{k}");
                let pour = champ.clone();
                view! {
                    <div class="ui-champ">
                        <label class="ui-champ__libelle" for=pour>{format!("Position de : {}", c.libelle)}</label>
                        <select id=champ class="ui-champ__controle"
                            disabled=move || fige.get()
                            prop:value=move || positions.with(|p| p.get(k).map(|x| x.1.clone()).unwrap_or_default())
                            on:change=move |ev| {
                                let v = event_target_value(&ev);
                                positions.update(|p| if let Some(x) = p.get_mut(k) { x.1 = v; });
                                match elements_ordre(&positions.get_untracked()) {
                                    Ok(e) => {
                                        alerte.set(None);
                                        envoyer.run(e);
                                    }
                                    Err(m) => alerte.set(Some(m)),
                                }
                            }>
                            {options_positions(n).into_iter().map(|(v, l)| view! { <option value=v>{l}</option> }).collect_view()}
                        </select>
                    </div>
                }
            }).collect_view()}
            {move || alerte.get().map(|m| view! { <p class="cdt-erreur" role="alert">{m}</p> })}
        </div>
    }
}
