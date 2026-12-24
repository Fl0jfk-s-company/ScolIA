//! Évaluations, lot V4 « absences, dispenses, aménagements, rattrapages » (socle 21).
//!
//! | Écran | Adresse |
//! |---|---|
//! | Rattrapages d'une évaluation (planifier, noter, déplacer, annuler, convoquer de nouveau, zéro), propositions d'absents, aménagements | `/web/evaluations/rattrapages/:id` (`?cours=` pour confirmer les propositions) |
//! | Dispenses d'un élève, absences répétées aux évaluations | `/web/evaluations/dispenses` |
//!
//! Règles d'écran : **l'absence ne vaut jamais 0** (le zéro n'existe que pour une évaluation de remplacement restée
//! « absent non justifié », par un acte explicite qui montre d'abord la référence réglementaire) ; **aucun motif de
//! santé** (une dispense est datée, sans motif ; un aménagement est un libellé fonctionnel du catalogue) ; les droits,
//! les échéances, les motifs exigés après l'échéance et les refus sont ceux du serveur, que l'écran montre tels quels.

pub mod modele;

use ent_types::evaluations_v4::{
    AbsenceRepeteeDto, AmenagementsEvaluationDto, DispenseDto, PropositionsDto, RattrapageDto,
    REFERENCE_ZERO,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use self::modele::{
    corps_annuler, corps_deplacer, corps_dispense, corps_noter, corps_planifier, corps_reconvoquer,
    corps_zero, est_en_cours, libelle_etat, libelle_issue, libelle_nature, libelle_nature_dispense,
    peut_reconvoquer, phrase_absences_repetees, phrase_echeance, phrase_planning,
    phrase_proposition, ton_etat, ChampsConvocation, MODALITES, NATURES,
};
use super::evaluations::ChoixPeriode;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Adresse des rattrapages d'une évaluation (`cours` : pour confirmer les propositions d'absents).
pub fn lien_rattrapages(evaluation: Uuid, cours: Option<Uuid>) -> String {
    match cours {
        Some(c) => format!("/web/evaluations/rattrapages/{evaluation}?cours={c}"),
        None => format!("/web/evaluations/rattrapages/{evaluation}"),
    }
}

fn ton(code: &str, echu: bool) -> TonEtat {
    match ton_etat(code, echu) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn options_modalites() -> Vec<(String, String)> {
    MODALITES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// « Prénom Nom » d'un élève (le serveur décide de ce qui est visible).
#[component]
fn NomEleve(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_eleve(eleve).await });
    view! {
        {move || match fiche.get() {
            Some(Ok(f)) => format!("{} {}", f.prenom, f.nom),
            _ => "Élève".to_string(),
        }}
    }
}

/// Les six champs d'une convocation.
#[derive(Clone, Copy)]
struct Conv {
    prevu_le: RwSignal<String>,
    heure: RwSignal<String>,
    lieu: RwSignal<String>,
    modalite: RwSignal<String>,
    echeance: RwSignal<String>,
    motif: RwSignal<String>,
}

impl Conv {
    fn nouveau() -> Self {
        Self {
            prevu_le: RwSignal::new(String::new()),
            heure: RwSignal::new(String::new()),
            lieu: RwSignal::new(String::new()),
            modalite: RwSignal::new(String::new()),
            echeance: RwSignal::new(String::new()),
            motif: RwSignal::new(String::new()),
        }
    }

    fn depuis(r: &RattrapageDto) -> Self {
        let c = Self::nouveau();
        c.prevu_le.set(r.prevu_le.format("%Y-%m-%d").to_string());
        c.heure.set(
            r.heure
                .map(|h| h.format("%H:%M").to_string())
                .unwrap_or_default(),
        );
        c.lieu.set(r.lieu.clone().unwrap_or_default());
        c.modalite.set(r.modalite.clone());
        c.echeance.set(r.echeance.format("%Y-%m-%d").to_string());
        c
    }

    fn lire(&self) -> ChampsConvocation {
        ChampsConvocation {
            prevu_le: self.prevu_le.get_untracked(),
            heure: self.heure.get_untracked(),
            lieu: self.lieu.get_untracked(),
            modalite: self.modalite.get_untracked(),
            echeance: self.echeance.get_untracked(),
            motif: self.motif.get_untracked(),
        }
    }
}

#[component]
fn ChampsConv(#[prop(into)] prefixe: String, conv: Conv, avec_motif: bool) -> impl IntoView {
    view! {
        <ChampTexte id=format!("{prefixe}-jour") libelle="Jour prévu" valeur=conv.prevu_le genre="date" requis=true/>
        <ChampTexte id=format!("{prefixe}-heure") libelle="Heure (facultatif)" valeur=conv.heure genre="time"/>
        <ChampTexte id=format!("{prefixe}-lieu") libelle="Lieu (facultatif)" valeur=conv.lieu/>
        <Selection id=format!("{prefixe}-modalite") libelle="Modalité" valeur=conv.modalite options=options_modalites()/>
        <ChampTexte
            id=format!("{prefixe}-echeance")
            libelle="À passer avant le (facultatif)"
            valeur=conv.echeance
            genre="date"
            aide="Par défaut : le jour prévu."
        />
        {avec_motif.then(|| view! {
            <ZoneTexte
                id=format!("{prefixe}-motif")
                libelle="Motif (exigé pour prolonger une échéance dépassée)"
                valeur=conv.motif
            />
        })}
    }
}

// ═══════════════════════════ Rattrapages d'une évaluation ═══════════════════════════

#[component]
pub fn PageRattrapages() -> impl IntoView {
    let params = use_params_map();
    let requete = use_query_map();
    let evaluation = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let cours = Memo::new(move |_| {
        requete
            .with(|q| q.get("cours"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Rattrapages"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Rattrapages et absents".to_string()
            sous_titre="Qui rattrape quand, qui était absent ou dispensé, quels aménagements prévoir.".to_string()
        />
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href="/web/evaluations">"Évaluations"</a>
            <span aria-hidden="true">" › "</span>
            <span>"Rattrapages"</span>
        </nav>
        {move || match evaluation.get() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Évaluation introuvable".to_string()>"Le lien ne désigne pas une évaluation."</Alerte> }.into_any(),
            Some(e) => view! { <Contenu evaluation=e cours=cours.get()/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(evaluation: Uuid, cours: Option<Uuid>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Liste evaluation=evaluation version=version ecriture=ecriture/>
        <Planifier evaluation=evaluation ecriture=ecriture/>
        <Propositions evaluation=evaluation cours=cours version=version ecriture=ecriture/>
        <Amenagements evaluation=evaluation/>
        <super::evaluations_seances::SectionsEvaluation evaluation=evaluation/>
    }
}

#[component]
fn Liste(evaluation: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva4_rattrapages(evaluation).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="rat-liste">
            <h2 id="rat-liste" class="vs-section-titre">"Convocations"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des rattrapages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune convocation".to_string()>"Aucun élève n'est convoqué pour cette évaluation."</EtatVide>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|r| view! { <Ligne r=r ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(r: RattrapageDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let version = r.version;
    let encours = est_en_cours(&r.etat);
    let reconvoquable = peut_reconvoquer(&r.etat);
    let zero_possible = r.zero_possible;
    let etat = libelle_etat(&r.etat);
    let ton_badge = ton(&r.etat, r.echu);
    let planning = phrase_planning(
        &date_longue(r.prevu_le),
        r.heure,
        r.lieu.as_deref(),
        &r.modalite,
    );
    let echeance = phrase_echeance(&date_longue(r.echeance), r.echu);
    let nature = libelle_nature(&r.nature);
    let zero_attribue = r.zero_attribue;

    let note = RwSignal::new(String::new());
    let absence = RwSignal::new(String::new());
    let motif_note = RwSignal::new(String::new());
    let dialogue_noter = RwSignal::new(false);
    let valider_note = move |_| match corps_noter(
        version,
        &note.get_untracked(),
        &absence.get_untracked(),
        &motif_note.get_untracked(),
    ) {
        Ok(corps) => {
            dialogue_noter.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4_noter(id, &corps)
                    .await
                    .map(|_| "Résultat enregistré.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };

    let conv = Conv::depuis(&r);
    let dialogue_deplacer = RwSignal::new(false);
    let valider_deplacement = move |_| match corps_deplacer(version, &conv.lire()) {
        Ok(corps) => {
            dialogue_deplacer.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4_deplacer(id, &corps)
                    .await
                    .map(|_| "Convocation déplacée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };

    let motif_annulation = RwSignal::new(String::new());
    let dialogue_annuler = RwSignal::new(false);
    let valider_annulation =
        move |_| match corps_annuler(version, &motif_annulation.get_untracked()) {
            Ok(corps) => {
                dialogue_annuler.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .eva4_annuler(id, &corps)
                        .await
                        .map(|_| "Convocation annulée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        };

    let conv_nouvelle = Conv::nouveau();
    let dialogue_reconvoquer = RwSignal::new(false);
    let valider_reconvocation = move |_| match corps_reconvoquer(&conv_nouvelle.lire()) {
        Ok(corps) => {
            dialogue_reconvoquer.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4_reconvoquer(id, &corps)
                    .await
                    .map(|_| "Élève convoqué de nouveau.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };

    let confirme = RwSignal::new(false);
    let motif_zero = RwSignal::new(String::new());
    let dialogue_zero = RwSignal::new(false);
    let valider_zero = move |_| match corps_zero(
        version,
        confirme.get_untracked(),
        &motif_zero.get_untracked(),
    ) {
        Ok(corps) => {
            dialogue_zero.set(false);
            ecriture.lancer(async move {
                session::client()
                    .eva4_zero(id, &corps)
                    .await
                    .map(|_| "Zéro attribué.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };

    view! {
        <li class="dis-personne">
            <p>
                <strong><NomEleve eleve=r.eleve_id/></strong>
                " "<Badge libelle=etat ton=ton_badge/>
                " "<span class="texte-attenue">{nature}</span>
            </p>
            <p>{planning}</p>
            <p class="texte-attenue">{echeance}</p>
            {zero_attribue.then(|| view! { <p class="texte-attenue">"Un zéro a été attribué."</p> })}
            <div class="dis-actions">
                {encours.then(|| view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| dialogue_noter.set(true))>"Saisir le résultat"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_deplacer.set(true))>"Déplacer"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_annuler.set(true))>"Annuler"</Bouton>
                    <super::evaluations_seances::InscrireSeance rattrapage=id ecriture=ecriture/>
                })}
                {reconvoquable.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_reconvoquer.set(true))>"Convoquer de nouveau"</Bouton>
                })}
                {zero_possible.then(|| view! {
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| dialogue_zero.set(true))>"Attribuer le zéro"</Bouton>
                })}
            </div>
            <Dialogue ouvert=dialogue_noter titre="Résultat du rattrapage".to_string() id=format!("rat-noter-{id}")>
                <ChampTexte id=format!("rat-note-{id}") libelle="Note (ou NN, DISP)" valeur=note/>
                <Selection
                    id=format!("rat-absence-{id}")
                    libelle="Ou : l'élève était absent"
                    valeur=absence
                    options=vec![
                        (String::new(), "Non, il a composé".to_string()),
                        ("justifiee".to_string(), "Absent, justifié".to_string()),
                        ("non_justifiee".to_string(), "Absent, non justifié".to_string()),
                    ]
                />
                <ZoneTexte id=format!("rat-motif-note-{id}") libelle="Motif (exigé pour noter après l'échéance, direction)" valeur=motif_note/>
                <p class="texte-attenue">"Une absence ne vaut jamais 0."</p>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_noter.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(valider_note)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=dialogue_deplacer titre="Déplacer la convocation".to_string() id=format!("rat-dlg-depl-{id}")>
                <ChampsConv prefixe=format!("rat-depl-{id}") conv=conv avec_motif=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_deplacer.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(valider_deplacement)>"Déplacer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=dialogue_annuler titre="Annuler la convocation".to_string() id=format!("rat-ann-{id}")>
                <ZoneTexte id=format!("rat-motif-ann-{id}") libelle="Motif (3 à 500 caractères)" valeur=motif_annulation requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_annuler.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(valider_annulation)>"Annuler la convocation"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=dialogue_reconvoquer titre="Convoquer de nouveau".to_string() id=format!("rat-dlg-reconv-{id}")>
                <ChampsConv prefixe=format!("rat-reconv-{id}") conv=conv_nouvelle avec_motif=false/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_reconvoquer.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(valider_reconvocation)>"Convoquer"</Bouton>
                </div>
            </Dialogue>
            <Dialogue ouvert=dialogue_zero titre="Attribuer le zéro".to_string() id=format!("rat-zero-{id}")>
                <Alerte niveau=Niveau::Avertissement titre="Référence réglementaire".to_string()>{REFERENCE_ZERO}</Alerte>
                <Case id=format!("rat-zero-ok-{id}") libelle="J'ai lu la référence ci-dessus" coche=confirme/>
                <ZoneTexte id=format!("rat-zero-motif-{id}") libelle="Motif (exigé du professeur du cours)" valeur=motif_zero/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dialogue_zero.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(valider_zero)>"Attribuer le zéro"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn Planifier(evaluation: Uuid, ecriture: Ecriture) -> impl IntoView {
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let conv = Conv::nouveau();
    let ajouter = Callback::new(move |(id, nom): (Uuid, String)| {
        eleves.update(|l| {
            if !l.iter().any(|(i, _)| *i == id) {
                l.push((id, nom));
            }
        });
    });
    let lancer = move |remplacement: bool| {
        let ids: Vec<Uuid> = eleves.get_untracked().iter().map(|(i, _)| *i).collect();
        match corps_planifier(evaluation, &ids, &conv.lire()) {
            Ok(corps) => {
                ecriture.lancer(async move {
                    let r = if remplacement {
                        session::client().eva4_convoquer_remplacement(&corps).await
                    } else {
                        session::client().eva4_planifier(&corps).await
                    };
                    r.map(|l| {
                        let _ = eleves.try_set(Vec::new());
                        format!("{} élève(s) convoqué(s).", l.len())
                    })
                });
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let moteur = use_droits_moteur();
    let remplace = Memo::new(move |_| moteur.get().a_etablissement("notes.corriger"));
    view! {
        <section class="ra-section" aria-labelledby="rat-plan">
            <h2 id="rat-plan" class="vs-section-titre">"Convoquer"</h2>
            <p class="texte-attenue">"Plusieurs élèves : une seule séance collective. L'évaluation de remplacement est réservée à la direction."</p>
            <RechercheEleve id="rat-eleve-q" libelle="Ajouter un élève (nom, prénom ou classe)" action="Convoquer" on_choisir=ajouter/>
            {move || {
                let l = eleves.get();
                (!l.is_empty()).then(|| view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|(id, nom)| view! {
                            <li class="dis-personne">
                                {nom}" "
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| eleves.update(|v| v.retain(|(i, _)| *i != id)))>"Retirer"</Bouton>
                            </li>
                        }).collect_view()}
                    </ul>
                })
            }}
            <ChampsConv prefixe="rat-plan" conv=conv avec_motif=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| lancer(false))>"Planifier le rattrapage"</Bouton>
                {move || remplace.get().then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Convoquer une évaluation de remplacement"</Bouton>
                })}
            </div>
        </section>
    }
}

#[component]
fn Propositions(
    evaluation: Uuid,
    cours: Option<Uuid>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let props = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva4_propositions(evaluation).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="rat-props">
            <h2 id="rat-props" class="vs-section-titre">"Absents et dispensés proposés"</h2>
            {move || match props.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des propositions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| props.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <ContenuPropositions p=p cours=cours evaluation=evaluation ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuPropositions(
    p: PropositionsDto,
    cours: Option<Uuid>,
    evaluation: Uuid,
    ecriture: Ecriture,
) -> impl IntoView {
    let vide = p.propositions.is_empty();
    let seance = p.seance_trouvee;
    let nb_partiels = p.inaptes_partiels.len();
    let nb_incoherences = p.incoherences.len();
    let confirmer = move |c: Uuid| {
        ecriture.lancer(async move {
            session::client()
                .eva4_appliquer(&ent_types::evaluations_v4::AppliquerPropositionsBody {
                    cours_id: c,
                    evaluation_id: evaluation,
                    eleves: None,
                })
                .await
                .map(|l| {
                    let ecrits = l.iter().filter(|a| a.issue == "ecrit").count();
                    let reste: Vec<String> = l
                        .iter()
                        .filter(|a| a.issue != "ecrit")
                        .map(libelle_issue)
                        .collect();
                    if reste.is_empty() {
                        format!("{ecrits} statut(s) écrit(s).")
                    } else {
                        format!("{ecrits} statut(s) écrit(s) · {}", reste.join(" · "))
                    }
                })
        });
    };
    view! {
        {(!seance).then(|| view! { <p class="texte-attenue">"Aucune séance du cours à la date de l'évaluation : rien n'est proposé par l'appel."</p> })}
        {vide.then(|| view! { <p class="texte-attenue">"Aucune absence ni dispense à proposer."</p> })}
        {(!vide).then(|| view! {
            <ul class="dis-personnes">
                {p.propositions.iter().map(|x| view! {
                    <li class="dis-personne">
                        <strong><NomEleve eleve=x.eleve_id/></strong>
                        " : "{phrase_proposition(x)}
                        {x.rattrapage_propose.then(|| view! { <span class="texte-attenue">" · un rattrapage peut être programmé"</span> })}
                    </li>
                }).collect_view()}
            </ul>
            <p class="texte-attenue">"Rien n'est écrit tant que vous ne confirmez pas ; une note déjà saisie n'est jamais écrasée."</p>
        })}
        {(nb_partiels > 0).then(|| view! {
            <p class="texte-attenue">{format!("{nb_partiels} élève(s) en inaptitude partielle : vous adaptez et notez, rien n'est pré-rempli.")}</p>
        })}
        {(nb_incoherences > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Appel et notes en désaccord".to_string()>
                {format!("{nb_incoherences} élève(s) sont notés alors que l'appel les dit absents : la note saisie prévaut, la vie scolaire est prévenue.")}
            </Alerte>
        })}
        {(!vide).then(|| match cours {
            Some(c) => view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer(c))>"Confirmer les propositions"</Bouton>
                </div>
            }.into_any(),
            None => view! { <p class="texte-attenue">"Ouvrez cette page depuis la grille du cours pour confirmer les propositions."</p> }.into_any(),
        })}
    }
}

#[component]
fn Amenagements(evaluation: Uuid) -> impl IntoView {
    let donnees =
        LocalResource::new(
            move || async move { session::client().eva4_amenagements(evaluation).await },
        );
    view! {
        <section class="ra-section" aria-labelledby="rat-amen">
            <h2 id="rat-amen" class="vs-section-titre">"Aménagements à prévoir"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des aménagements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(a)) => view! { <ContenuAmenagements a=a/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuAmenagements(a: AmenagementsEvaluationDto) -> impl IntoView {
    let vide = a.eleves.is_empty();
    view! {
        <p class="texte-attenue">{format!("Évaluation du {}", date_longue(a.date_eval))}</p>
        {vide.then(|| view! { <p class="texte-attenue">"Aucun aménagement déclaré pour les élèves de cette évaluation."</p> })}
        <ul class="dis-personnes">
            {a.eleves.into_iter().map(|e| view! {
                <li class="dis-personne">
                    <strong><NomEleve eleve=e.eleve_id/></strong>
                    <ul>
                        {e.amenagements.iter().map(|m| view! { <li>{m.libelle.clone()}</li> }).collect_view()}
                    </ul>
                    {e.alerte.clone().map(|t| view! { <Alerte niveau=Niveau::Avertissement titre="À anticiper".to_string()>{t}</Alerte> })}
                </li>
            }).collect_view()}
        </ul>
        <p class="texte-attenue">"Seul le libellé fonctionnel de l'aménagement est affiché : jamais le plan ni un diagnostic."</p>
    }
}

// ═══════════════════════════ Dispenses et absences répétées ═══════════════════════════

#[component]
pub fn PageDispenses() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom))));
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    let periode = RwSignal::new(String::new());
    let moteur = use_droits_moteur();
    // Mêmes droits que le serveur : lire ou corriger les notes de l'établissement pour les dispenses.
    let dispenses = Memo::new(move |_| {
        let m = moteur.get();
        m.a_etablissement("notes.lire") || m.a_etablissement("notes.corriger")
    });
    let toutes = Memo::new(move |_| moteur.get().a_etablissement("notes.lire"));
    view! {
        <Title text="Dispenses et absences aux évaluations"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Dispenses et absences".to_string()
            sous_titre="Dispenses datées sans motif, absences répétées aux évaluations.".to_string()
        />
        {move || dispenses.get().then(|| view! {
            <section class="ra-section" aria-labelledby="dis-choix">
                <h2 id="dis-choix" class="vs-section-titre">"Dispenses d'un élève"</h2>
                <RechercheEleve id="dsp-eleve-q" libelle="Rechercher un élève (nom, prénom ou classe)" action="Voir les dispenses de" on_choisir=choisir/>
                {move || eleve.get().map(|(id, nom)| view! { <DispensesEleve eleve=id nom=nom/> })}
            </section>
        })}
        <section class="ra-section" aria-labelledby="dsp-rep">
            <h2 id="dsp-rep" class="vs-section-titre">"Absences répétées aux évaluations"</h2>
            {move || match periodes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <div class="jvs-barre"><ChoixPeriode valeur=periode periodes=l/></div> }.into_any(),
            }}
            {move || Uuid::parse_str(&periode.get()).ok().map(|p| if toutes.get() {
                view! { <AbsencesRepetees periode=p cours=None/> }.into_any()
            } else {
                view! { <AbsencesDeMesCours periode=p/> }.into_any()
            })}
        </section>
    }
}

#[component]
fn DispensesEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eva4_dispenses(eleve).await }
    });
    let matieres = LocalResource::new(|| async { session::client().matieres_catalogue().await });
    let matiere = RwSignal::new(String::new());
    let nature = RwSignal::new("dispense".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let declarer = move |_| match corps_dispense(
        eleve,
        &matiere.get_untracked(),
        &nature.get_untracked(),
        &du.get_untracked(),
        &au.get_untracked(),
    ) {
        Ok(corps) => {
            ecriture.lancer(async move {
                session::client()
                    .eva4_declarer_dispense(&corps)
                    .await
                    .map(|_| "Dispense déclarée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let moteur = use_droits_moteur();
    let corrige = Memo::new(move |_| moteur.get().a_etablissement("notes.corriger"));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3>{nom}</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des dispenses…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune dispense."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|d| view! { <LigneDispense d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {move || corrige.get().then(|| view! {
            <h3>"Déclarer une dispense"</h3>
            <p class="texte-attenue">"Une dispense est datée et sans motif : n'écrivez aucune information de santé."</p>
            {move || {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Tous les enseignements".to_string()))
                    .chain(match matieres.get() {
                        Some(Ok(l)) => l.into_iter().map(|m| (m.id.to_string(), m.libelle)).collect(),
                        _ => Vec::new(),
                    })
                    .collect();
                view! { <Selection id="dsp-matiere" libelle="Enseignement" valeur=matiere options=options/> }
            }}
            <Selection id="dsp-nature" libelle="Nature" valeur=nature options=natures.clone()/>
            <ChampTexte id="dsp-du" libelle="À partir du" valeur=du genre="date" requis=true/>
            <ChampTexte id="dsp-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(declarer)>"Déclarer la dispense"</Bouton>
            </div>
        })}
    }
}

#[component]
fn LigneDispense(d: DispenseDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let retiree = d.retiree;
    let periode = match d.au {
        Some(au) => format!("Du {} au {}", date_longue(d.du), date_longue(au)),
        None => format!("À partir du {}", date_longue(d.du)),
    };
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .eva4_retirer_dispense(id)
                .await
                .map(|()| "Dispense retirée.".to_string())
        });
    };
    let moteur = use_droits_moteur();
    let corrige = Memo::new(move |_| moteur.get().a_etablissement("notes.corriger"));
    view! {
        <li class="dis-personne">
            <p>
                <strong>{libelle_nature_dispense(&d.nature)}</strong>
                " "{retiree.then(|| view! { <Badge libelle="Retirée" ton=TonEtat::Neutre/> })}
            </p>
            <p class="texte-attenue">{periode}</p>
            {move || (!retiree && corrige.get()).then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer"</Bouton>
                </div>
            })}
        </li>
    }
}

/// Sans lecture de tout l'établissement : le serveur demande un cours.
#[component]
fn AbsencesDeMesCours(periode: Uuid) -> impl IntoView {
    let cours = RwSignal::new(String::new());
    let liste = LocalResource::new(|| async { session::client().eva3_enseignements().await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de vos cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(l.into_iter().map(|c| (c.cours_id.to_string(), format!("{} · {}", c.cible_code, c.libelle))))
                    .collect();
                view! { <Selection id="dsp-cours" libelle="Mon cours" valeur=cours options=options/> }.into_any()
            }
        }}
        {move || Uuid::parse_str(&cours.get()).ok().map(|c| view! { <AbsencesRepetees periode=periode cours=Some(c)/> })}
    }
}

#[component]
fn AbsencesRepetees(periode: Uuid, cours: Option<Uuid>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .eva4_absences_repetees(periode, cours)
            .await
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des absences répétées…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève n'a manqué plusieurs évaluations sans justification."</p> }.into_any(),
            Some(Ok(l)) => view! { <ListeAbsences l=l/> }.into_any(),
        }}
    }
}

#[component]
fn ListeAbsences(l: Vec<AbsenceRepeteeDto>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|a| view! {
                <li class="dis-personne">
                    <strong><NomEleve eleve=a.eleve_id/></strong>
                    <p class="texte-attenue">{phrase_absences_repetees(a.nb_evaluations, a.remplacement_convoque)}</p>
                </li>
            }).collect_view()}
        </ul>
        <p class="texte-attenue">"Une absence ne vaut jamais 0 : seule une évaluation de remplacement manquée sans justification peut mener à un zéro, par décision de la direction."</p>
    }
}

/// Lien utilisable depuis d'autres écrans d'évaluations.
#[component]
pub fn LienRattrapages(evaluation: Uuid, cours: Option<Uuid>) -> impl IntoView {
    view! { <LienBouton href=lien_rattrapages(evaluation, cours) variante=Variante::Secondaire>"Rattrapages"</LienBouton> }
}
