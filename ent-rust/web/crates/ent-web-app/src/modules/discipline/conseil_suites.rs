//! Autour de la séance : la procédure devant le conseil (saisine, avis, décision après avis), le dossier consulté par
//! les membres, les recours et le dossier d'appel.
//!
//! | Écran | Adresse |
//! |---|---|
//! | Procédure et conseil | `/web/discipline/procedures/:id/conseil` |
//! | Dossier des membres | `/web/discipline/conseil/seances/:id/dossier/:pid` |
//! | Recours contre une sanction | `/web/discipline/conseil/recours/:id` (identifiant de la sanction) |

use super::ReserveDirection;
use ent_types::discipline_d3::ProcedureDto;
use ent_web_api::discipline_d5::{
    AvisVue, DecisionApresAvisBody, DossierAppel, DossierMembre, IssueBody, RecoursBody, RecoursVue,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::conseil::{
    avec_vide, date_requise, libelle, libelle_etat_seance, lien_recours, lien_seance, texte,
    ChampsSanction, FormulaireSanction, RACINE,
};
use super::modele_d3::{
    est_close, libelle_etat_procedure, libelle_nature_piece, options, CATEGORIES_SANCTION, SURSIS,
};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

const NATURES_RECOURS: &[(&str, &str)] = &[
    ("appel_recteur", "Appel au recteur"),
    ("gracieux", "Recours gracieux"),
    ("hierarchique", "Recours hiérarchique"),
    (
        "contentieux_administratif",
        "Recours devant le tribunal administratif",
    ),
    ("interne_prive", "Recours interne du règlement"),
    ("mediation_tutelle", "Médiation de la tutelle"),
    (
        "contentieux_judiciaire",
        "Recours devant le juge judiciaire",
    ),
];
const AUTEURS_RECOURS: &[(&str, &str)] = &[
    ("eleve_majeur", "Élève majeur"),
    ("representant", "Représentant légal"),
    ("chef", "Chef d'établissement"),
];
const ISSUES_RECOURS: &[(&str, &str)] = &[
    ("confirmee", "Décision confirmée"),
    ("reformee", "Décision réformée"),
    ("annulee", "Décision annulée"),
    ("irrecevable", "Recours irrecevable"),
    ("desistement", "Désistement"),
];

fn identifiant(nom: &'static str) -> impl Fn() -> Option<Uuid> + Copy {
    let params = use_params_map();
    move || {
        params
            .read()
            .get(nom)
            .and_then(|s| Uuid::parse_str(&s).ok())
    }
}

// ═══════════════════════════ La procédure devant le conseil ═══════════════════════════

#[component]
pub fn PageProcedureConseil() -> impl IntoView {
    let id = identifiant("id");
    let version = RwSignal::new(0u32);
    let dossier = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client().discipline_procedure(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Procédure et conseil de discipline"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la procédure…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Procédure introuvable" message="Ce lien ne désigne aucune procédure."/>
            }.into_any(),
            Some(Ok(Some(p))) => view! { <ProcedureConseil p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn ProcedureConseil(p: ProcedureDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let direction = super::est_direction();
    let id = p.id;
    let saisissable = !est_close(&p.etat) && (p.etat == "engagee" || p.etat == "information_emise");
    let saisie = p.etat == "conseil_saisi";
    let prive = p.cadre != "eple";
    let ouvert = RwSignal::new(false);
    let saisir = move |_| {
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_saisir(id)
                .await
                .map(|_| "Conseil de discipline saisi.".to_string())
        });
    };
    let sanction = p.sanction.as_ref().map(|s| (s.id, s.numero.clone()));
    view! {
        <EnTetePage surtitre="Conseil de discipline".to_string() titre=p.numero.clone()>
            <LienBouton href=format!("/web/discipline/procedures/{id}") variante=Variante::Secondaire>"Dossier de la procédure"</LienBouton>
            <LienBouton href=RACINE variante=Variante::Secondaire>"Tâches du conseil"</LienBouton>
        </EnTetePage>
        <p><NomEleve eleve=p.eleve_id/>" "<Badge libelle=libelle_etat_procedure(&p.etat) ton=TonEtat::Info/></p>
        {move || (saisissable && direction.get() && moteur.get().a("discipline.conseil.gerer")).then(|| view! {
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Saisir le conseil de discipline"</Bouton>
            </div>
        })}
        <Dialogue ouvert=ouvert titre="Saisir le conseil de discipline".to_string() id=format!("cd-saisine-{id}")>
            <p>"La décision ne pourra plus être prise par le chef d'établissement seul."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(saisir)>"Saisir"</Bouton>
            </div>
        </Dialogue>
        {saisie.then(|| view! {
            <p>"Le conseil est saisi. "<ReserveDirection><a href="/web/discipline/conseil/nouvelle">"Planifier une séance"</a></ReserveDirection></p>
        })}
        {prive.then(|| view! { <AvisDuConseil procedure=id ecriture=ecriture/> })}
        {sanction.map(|(sid, numero)| view! {
            <p>{format!("Sanction {numero} · ")}<a href=lien_recours(sid)>"Recours et dossier d'appel"</a></p>
        })}
    }
}

#[component]
fn AvisDuConseil(procedure: Uuid, ecriture: Ecriture) -> impl IntoView {
    let avis = LocalResource::new(move || async move {
        session::client()
            .discipline_conseil_avis_procedure(procedure)
            .await
    });
    view! {
        <section aria-labelledby="cd-avis-titre">
            <h2 id="cd-avis-titre" class="dis-titre-section">"Avis du conseil"</h2>
            {move || match avis.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'avis…"/> }.into_any(),
                // 409 : la séance n'a pas encore eu lieu, ce n'est pas une erreur.
                Some(Err(ent_web_api::ApiError::Conflit(_))) => view! {
                    <p class="texte-attenue">"Le conseil n'a pas encore rendu son avis."</p>
                }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/>
                }.into_any(),
                Some(Ok(a)) => view! { <Avis a=a ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Avis(a: AvisVue, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let procedure = a.procedure_id;
    let attendue = a.decision_attendue;
    let resume = match &a.vote {
        Some(v) => format!(
            "Proposition : {} ({} pour, {} contre, {} blancs ou nuls)",
            v.proposition, v.pour, v.contre, v.blancs_nuls
        ),
        None => format!(
            "Aucune sanction proposée : {}",
            a.motif_sans_sanction.clone().unwrap_or_default()
        ),
    };
    view! {
        <p><a href=lien_seance(a.seance_id)>{format!("Séance {}", a.seance_numero)}</a>{format!(" · rendu le {}", date_longue(a.rendu_le))}</p>
        <p>{resume}</p>
        {move || (attendue && moteur.get().a("discipline.conseil.gerer")).then(|| view! {
            <ReserveDirection><DecisionApresAvis procedure=procedure ecriture=ecriture/></ReserveDirection>
        })}
    }
}

#[component]
fn DecisionApresAvis(procedure: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let sens = RwSignal::new("sanction".to_string());
    let motif = RwSignal::new(String::new());
    let ecart = RwSignal::new(String::new());
    let remise = RwSignal::new(false);
    let champs = ChampsSanction::nouveau();
    let confirmer = move |_| {
        let sanction = if sens.get() == "sanction" {
            match champs.corps(None) {
                Ok(c) => Some(c),
                Err(m) => {
                    ecriture.erreur.set(Some(m.to_string()));
                    return;
                }
            }
        } else {
            None
        };
        let b = DecisionApresAvisBody {
            motif_sans_sanction: if sanction.is_none() {
                texte(&motif.get())
            } else {
                None
            },
            sanction,
            motif_ecart: texte(&ecart.get()),
            remise_main_propre: remise.get(),
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_decider_apres_avis(procedure, &b)
                .await
                .map(|d| {
                    let ecart = if d.ecart_avis {
                        " Elle s'écarte de l'avis."
                    } else {
                        ""
                    };
                    format!(
                        "Décision enregistrée : {} exemplaire(s) à notifier.{ecart}",
                        d.decision.exemplaires.len()
                    )
                })
        });
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Décider après avis"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Décision après avis".to_string() id=format!("cd-apres-{procedure}")>
            <p>"La décision est notifiée par recommandé. Elle ne se modifie pas."</p>
            <Selection id=format!("cd-apres-sens-{procedure}") libelle="Décision".to_string() valeur=sens
                options=options(&[("sanction", "Prononcer une sanction"), ("aucune", "Aucune sanction")])/>
            {move || if sens.get() == "sanction" {
                view! {
                    <FormulaireSanction prefixe=format!("cd-apres-{procedure}-s") champs=champs avec_categorie=true/>
                    <Case id=format!("cd-apres-remise-{procedure}") libelle="Aussi remise en main propre".to_string() coche=remise/>
                }.into_any()
            } else {
                view! {
                    <ZoneTexte id=format!("cd-apres-motif-{procedure}") libelle="Motif de l'absence de sanction".to_string()
                        valeur=motif requis=true/>
                }.into_any()
            }}
            <ZoneTexte id=format!("cd-apres-ecart-{procedure}") libelle="Si la décision s'écarte de l'avis : motif".to_string()
                valeur=ecart/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Prononcer et notifier"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════ Dossier consulté par les membres ═══════════════════════════

/// Séances où la personne connectée siège : dossiers à lire et, pour le secrétaire, la séance à tenir. Rien ne
/// s'affiche pour qui ne siège pas (ni en cas d'échec : ce rappel ne doit pas gêner l'écran qui le porte).
#[component]
pub fn MesSeancesConseil() -> impl IntoView {
    let seances =
        LocalResource::new(|| async { session::client().discipline_conseil_mes_seances().await });
    move || {
        let l = match seances.get() {
            Some(Ok(l)) if !l.is_empty() => l,
            _ => return ().into_any(),
        };
        view! {
            <section class="classe-section" aria-labelledby="cd-mes-seances">
                <h2 id="cd-mes-seances" class="dis-titre-section">"Conseil de discipline : vous siégez"</h2>
                <ul class="dis-personnes">
                    {l.into_iter().map(|s| {
                        let seance = s.id;
                        view! {
                            <li class="dis-personne">
                                <p>
                                    {format!("Séance {} · {} · {} ", s.numero, date_heure_paris(s.debut), s.lieu)}
                                    <Badge libelle=libelle_etat_seance(&s.etat) ton=TonEtat::Info/>
                                </p>
                                {(s.secretaire && s.etat != "planifiee").then(|| view! {
                                    <p><a href=lien_seance(seance)>"Tenir la séance et signer le procès-verbal"</a></p>
                                })}
                                {(!s.dossiers.is_empty()).then(|| view! {
                                    <p class="texte-attenue">{format!(
                                        "Dossiers confidentiels, consultables jusqu'au {} ; chaque lecture est enregistrée.",
                                        date_longue(s.accessible_jusqu_au)
                                    )}</p>
                                })}
                                <ul>
                                    {s.dossiers.into_iter().map(|d| view! {
                                        <li><a href=format!("{}/dossier/{}", lien_seance(seance), d.procedure_id)>
                                            {format!("Lire le dossier {}", d.numero)}
                                        </a></li>
                                    }).collect_view()}
                                </ul>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        }
        .into_any()
    }
}

#[component]
pub fn PageDossierMembre() -> impl IntoView {
    let id = identifiant("id");
    let pid = identifiant("pid");
    let dossier = LocalResource::new(move || {
        let ids = id().zip(pid());
        async move {
            match ids {
                Some((s, p)) => session::client()
                    .discipline_conseil_dossier_membre(s, p)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Dossier pour le conseil"/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Dossier introuvable" message="Ce lien ne désigne aucun dossier."/>
            }.into_any(),
            Some(Ok(Some(d))) => view! { <Membre d=d/> }.into_any(),
        }}
    }
}

#[component]
fn Membre(d: DossierMembre) -> impl IntoView {
    view! {
        <EnTetePage
            surtitre="Dossier confidentiel".to_string()
            titre=d.numero.clone()
            sous_titre=format!("Consultable jusqu'au {}. Chaque lecture est enregistrée.", date_longue(d.accessible_jusqu_au))
        />
        <h2 class="dis-titre-section">"Faits reprochés"</h2>
        <p class="dis-recit">{d.faits_reproches.clone()}</p>
        <h2 class="dis-titre-section">"Pièces"</h2>
        {d.pieces.into_iter().map(|x| view! {
            <h3>{format!("{} — {}", libelle_nature_piece(&x.nature), date_heure_paris(x.emise_le))}</h3>
            <p class="dis-recit">{x.contenu}</p>
        }).collect_view()}
        <h2 class="dis-titre-section">"Défense écrite"</h2>
        {d.defenses_ecrites.is_empty().then(|| view! { <p class="texte-attenue">"Aucune observation écrite."</p> })}
        {d.defenses_ecrites.into_iter().map(|t| view! { <p class="dis-recit">{t}</p> }).collect_view()}
        <h2 class="dis-titre-section">"Antécédents"</h2>
        {d.antecedents.is_empty().then(|| view! { <p class="texte-attenue">"Aucun antécédent au dossier."</p> })}
        <ul>
            {d.antecedents.into_iter().map(|a| view! {
                <li>{format!("{} — {} — {}", libelle(CATEGORIES_SANCTION, &a.categorie),
                    date_longue(a.decision_le), libelle(SURSIS, &a.sursis))}</li>
            }).collect_view()}
        </ul>
    }
}

// ═══════════════════════════ Recours ═══════════════════════════

#[component]
pub fn PageRecoursSanction() -> impl IntoView {
    let id = identifiant("id");
    let version = RwSignal::new(0u32);
    let recours = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client()
                    .discipline_recours_sanction(id)
                    .await
                    .map(|l| Some((id, l))),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Recours contre une sanction"/>
        <EnTetePage surtitre="Discipline".to_string() titre="Recours et dossier d'appel".to_string()>
            <LienBouton href=RACINE variante=Variante::Secondaire>"Tâches du conseil"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || match recours.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des recours…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| recours.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Sanction introuvable" message="Ce lien ne désigne aucune sanction."/>
            }.into_any(),
            Some(Ok(Some((sid, l)))) => view! { <Recours sanction=sid recours=l ecriture=ecriture/> }.into_any(),
        }}
        {move || id().map(|sid| view! { <ReserveDirection><Appel sanction=sid/></ReserveDirection> })}
    }
}

fn ligne_recours(r: &RecoursVue) -> String {
    let mut t = format!(
        "{} — {} — formé le {}",
        libelle(NATURES_RECOURS, &r.nature),
        libelle(AUTEURS_RECOURS, &r.auteur),
        date_longue(r.forme_le)
    );
    if !r.dans_le_delai {
        t.push_str(" — hors délai");
    }
    if let Some(d) = r.decision_due_le.filter(|_| r.issue.is_none()) {
        t.push_str(&format!(" — décision due le {}", date_longue(d)));
    }
    if let Some(i) = &r.issue {
        t.push_str(&format!(" — {}", libelle(ISSUES_RECOURS, i)));
        if let Some(d) = r.issue_le {
            t.push_str(&format!(" le {}", date_longue(d)));
        }
    }
    t
}

#[component]
fn Recours(sanction: Uuid, recours: Vec<RecoursVue>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let nature = RwSignal::new(String::new());
    let auteur = RwSignal::new(String::new());
    let forme_le = RwSignal::new(String::new());
    let former = move |_| match date_requise(&forme_le.get()) {
        Ok(d) => {
            let b = RecoursBody {
                nature: nature.get(),
                auteur: auteur.get(),
                forme_le: d,
            };
            if b.nature.is_empty() || b.auteur.is_empty() {
                ecriture.erreur.set(Some(
                    "Choisissez la nature et l'auteur du recours.".to_string(),
                ));
                return;
            }
            ecriture.lancer(async move {
                session::client()
                    .discipline_recours_former(sanction, &b)
                    .await
                    .map(|r| {
                        if r.dans_le_delai {
                            "Recours enregistré.".to_string()
                        } else {
                            "Recours enregistré ; il est hors délai.".to_string()
                        }
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <h2 class="dis-titre-section">"Recours"</h2>
        {recours.is_empty().then(|| view! { <p class="texte-attenue">"Aucun recours enregistré."</p> })}
        <ul class="dis-personnes">
            {recours.into_iter().map(|r| {
                let en_cours = r.issue.is_none();
                let rid = r.id;
                view! {
                    <li class="dis-personne">
                        <p>{ligne_recours(&r)}</p>
                        {r.issue_motif.clone().map(|m| view! { <p class="texte-attenue">{m}</p> })}
                        {r.sanction_nouvelle_id.map(|n| view! { <p><a href=lien_recours(n)>"Sanction qui la remplace"</a></p> })}
                        {en_cours.then(|| view! { <ReserveDirection><Trancher recours=rid ecriture=ecriture/></ReserveDirection> })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {move || moteur.get().a("discipline.recours.gerer").then(|| view! {
            <section class="classe-section" aria-labelledby="cd-recours-nouveau">
                <h2 id="cd-recours-nouveau" class="dis-titre-section">"Enregistrer un recours"</h2>
                <Selection id="cd-rec-nature".to_string() libelle="Nature".to_string() valeur=nature
                    options=avec_vide("Choisir…", NATURES_RECOURS)/>
                <Selection id="cd-rec-auteur".to_string() libelle="Auteur".to_string() valeur=auteur
                    options=avec_vide("Choisir…", AUTEURS_RECOURS)/>
                <ChampTexte id="cd-rec-date".to_string() libelle="Formé le".to_string() valeur=forme_le genre="date" requis=true/>
                <Bouton variante=Variante::Primaire on_click=Callback::new(former)>"Enregistrer le recours"</Bouton>
            </section>
        })}
    }
}

#[component]
fn Trancher(recours: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let issue = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let champs = ChampsSanction::nouveau();
    let confirmer = move |_| {
        let corps = (|| -> Result<_, &'static str> {
            if issue.get().is_empty() {
                return Err("Choisissez l'issue.");
            }
            let reforme = if issue.get() == "reformee" {
                Some(champs.corps(None)?)
            } else {
                None
            };
            Ok(IssueBody {
                issue: issue.get(),
                issue_le: date_requise(&le.get())?,
                motif: motif.get().trim().to_string(),
                reforme,
            })
        })();
        match corps {
            Ok(b) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .discipline_recours_trancher(recours, &b)
                        .await
                        .map(|_| "Issue du recours enregistrée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Enregistrer l'issue"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Issue du recours".to_string() id=format!("cd-issue-{recours}")>
            <Selection id=format!("cd-issue-sens-{recours}") libelle="Issue".to_string() valeur=issue
                options=avec_vide("Choisir…", ISSUES_RECOURS)/>
            <ChampTexte id=format!("cd-issue-le-{recours}") libelle="Décidée le".to_string() valeur=le genre="date" requis=true/>
            <ZoneTexte id=format!("cd-issue-motif-{recours}") libelle="Motif".to_string() valeur=motif requis=true/>
            {move || (issue.get() == "reformee").then(|| view! {
                <p>"Sanction qui remplace la première :"</p>
                <FormulaireSanction prefixe=format!("cd-issue-{recours}-s") champs=champs avec_categorie=true/>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Le dossier d'appel n'est chargé qu'à la demande : chaque export est tracé par le serveur.
#[component]
fn Appel(sanction: Uuid) -> impl IntoView {
    let demande = RwSignal::new(false);
    let dossier = LocalResource::new(move || {
        let voulu = demande.get();
        async move {
            if voulu {
                session::client()
                    .discipline_recours_dossier_appel(sanction)
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="cd-appel">
            <h2 id="cd-appel" class="dis-titre-section">"Dossier d'appel"</h2>
            {move || (!demande.get()).then(|| view! {
                <p class="texte-attenue">"Réservé à la direction. Chaque préparation est enregistrée."</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(true))>"Préparer le dossier d'appel"</Bouton>
            })}
            {move || match dossier.get() {
                None => view! { <Squelette lignes=4 libelle="Préparation du dossier…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
                }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(d))) => view! { <ContenuAppel d=d/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuAppel(d: DossierAppel) -> impl IntoView {
    let s = d.sanction;
    let p = d.procedure;
    view! {
        <Alerte niveau=Niveau::Info titre="Dossier confidentiel : à transmettre à l'autorité de recours seulement".to_string()/>
        <h3>{format!("Sanction {} — {}", s.numero, libelle(CATEGORIES_SANCTION, &s.categorie))}</h3>
        <p>{format!("Décidée le {}", date_longue(s.decision_le))}</p>
        {s.motivation.map(|m| view! { <p class="dis-recit">{m}</p> })}
        <h3>{format!("Procédure {} — faits reprochés", p.numero)}</h3>
        <p class="dis-recit">{p.faits_reproches}</p>
        <h3>"Pièces"</h3>
        {p.pieces.into_iter().map(|x| view! {
            <h4>{format!("{} — {}", libelle_nature_piece(&x.nature), date_heure_paris(x.emise_le))}</h4>
            <p class="dis-recit">{x.contenu}</p>
        }).collect_view()}
        <h3>"Remises"</h3>
        <ul>
            {p.exemplaires.into_iter().map(|x| view! {
                <li>{format!("{} — {}{}", libelle_nature_piece(&x.nature), x.nom.unwrap_or_default(),
                    x.date_retenue.map(|t| format!(" — retenue le {}", date_heure_paris(t))).unwrap_or_default())}</li>
            }).collect_view()}
        </ul>
        <h3>"Défense"</h3>
        <ul>
            {p.defense.into_iter().map(|x| view! {
                <li>{format!("{} — {}", date_heure_paris(x.tenue_le), x.texte.unwrap_or_default())}</li>
            }).collect_view()}
        </ul>
        <h3>"Auditions"</h3>
        <ul>
            {d.auditions.into_iter().map(|a| view! {
                <li>{format!("{} {} — {}", a.qualite.replace('_', " "), a.nom.unwrap_or_default(),
                    if a.silence { "a choisi de se taire".to_string() } else { a.resume.unwrap_or_default() })}</li>
            }).collect_view()}
        </ul>
        <h3>"Votes"</h3>
        <ul>
            {d.votes.into_iter().map(|v| view! {
                <li>{format!("Tour {} : {} — {} pour, {} contre, {} blancs ou nuls", v.tour, v.proposition,
                    v.pour, v.contre, v.blancs_nuls)}</li>
            }).collect_view()}
        </ul>
        <h3>"Procès-verbaux"</h3>
        {d.seances.into_iter().filter_map(|x| x.pv_texte.map(|t| (x.numero, t))).map(|(n, t)| view! {
            <h4>{n}</h4>
            <p class="dis-recit">{t}</p>
        }).collect_view()}
        <h3>"Recours"</h3>
        <ul>{d.recours.iter().map(|r| view! { <li>{ligne_recours(r)}</li> }).collect_view()}</ul>
    }
}
