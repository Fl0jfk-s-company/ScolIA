//! Une séance du conseil de discipline (`/web/discipline/conseil/seances/:id`) : composition, convocations,
//! ouverture, report, annulation, auditions, votes, décisions ou avis, clôture, procès-verbal.
//!
//! La séance est tenue par la direction ou par le secrétaire désigné : les gestes de séance ne sont pas masqués selon
//! le droit du moteur, le serveur juge et l'écran montre son refus tel quel.

use super::ReserveDirection;
use ent_web_api::discipline_d5::{
    AuditionBody, AvisBody, ConvocationBody, DecisionConseilBody, InscriptionVue, MembreVue,
    ReportBody, SeanceDetail, SeanceVue, SiegeBody, SiegeVue, VoteBody, VoteVue,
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
    avec_vide, instant, libelle, libelle_etat_seance, libelle_formation, lien_procedure_conseil,
    lien_seance, texte, ChampsSanction, FormulaireSanction, QUALITES_MEMBRE, RACINE,
};
use super::modele_d3::{
    libelle_etat_remise, libelle_mode_remise, libelle_qualite, nombre_optionnel, options,
    CATEGORIES_SANCTION,
};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, date_heure_paris, date_longue};

const MOTIFS_DEPORT: &[(&str, &str)] = &[
    (
        "lien_personnel",
        "Lien personnel déclaré avec l'élève ou la victime",
    ),
    ("parent_eleve_concerne", "Parent de l'élève qui comparaît"),
    ("eleve_sous_procedure", "Élève lui-même sous procédure"),
    ("eleve_exclu", "Élève exclu temporairement cette année"),
    ("demandeur", "Auteur de la demande de comparution"),
    ("victime_temoin", "Victime ou témoin des faits"),
    ("autre", "Autre motif"),
];
const QUALITES_AUDITION: &[(&str, &str)] = &[
    ("eleve", "Élève"),
    ("representant_legal", "Représentant légal"),
    ("personne_assistante", "Personne qui assiste l'élève"),
    ("professeur", "Professeur de la classe"),
    ("delegue", "Délégué de la classe"),
    ("temoin", "Témoin"),
    ("autre", "Autre personne utile"),
];
const MODES_PARTIES: &[(&str, &str)] = &[
    ("recommande", "Lettre recommandée avec accusé de réception"),
    (
        "remise_main_propre",
        "Remise en main propre contre signature",
    ),
];
const MODES_MEMBRES: &[(&str, &str)] = &[
    ("courriel", "Courriel"),
    ("courrier_simple", "Courrier simple"),
    ("coffre", "Espace documents de l'ENT"),
    (
        "remise_main_propre",
        "Remise en main propre contre signature",
    ),
    ("recommande", "Lettre recommandée avec accusé de réception"),
];
const VOIX: &[(&str, &str)] = &[
    ("", "Pas de partage des voix"),
    ("pour", "Voix prépondérante : pour"),
    ("contre", "Voix prépondérante : contre"),
];

fn nom_siege(s: &SiegeVue) -> String {
    s.nom
        .clone()
        .unwrap_or_else(|| "Membre sans nom".to_string())
}

#[component]
pub fn PageSeanceConseil() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let seance = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client()
                    .discipline_conseil_seance(id)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reportee = RwSignal::new(None::<SeanceVue>);
    view! {
        <Title text="Séance du conseil de discipline"/>
        <RetourEcriture ecriture=ecriture/>
        {move || reportee.get().map(|s| view! {
            <Alerte niveau=Niveau::Succes titre=format!("Nouvelle séance {}", s.numero)>
                <p><a href=lien_seance(s.id)>"Ouvrir la nouvelle séance : de nouvelles convocations sont dues"</a></p>
            </Alerte>
        })}
        {move || match seance.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de la séance…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| seance.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Séance introuvable" message="Ce lien ne désigne aucune séance."/>
            }.into_any(),
            Some(Ok(Some(d))) => view! { <Seance d=d ecriture=ecriture reportee=reportee/> }.into_any(),
        }}
    }
}

#[component]
fn Seance(
    d: SeanceDetail,
    ecriture: Ecriture,
    reportee: RwSignal<Option<SeanceVue>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = move || moteur.get().a("discipline.conseil.gerer");
    let s = d.seance.clone();
    let id = s.id;
    let planifiee = s.etat == "planifiee";
    let ouverte = s.etat == "ouverte";
    let tenue = s.etat == "tenue";
    let pv = s.pv_texte.clone();
    let signatures = format!(
        "Signature du président : {} · signature du secrétaire : {}",
        s.pv_president_le
            .map(date_heure_paris)
            .unwrap_or_else(|| "attendue".to_string()),
        s.pv_secretaire_le
            .map(date_heure_paris)
            .unwrap_or_else(|| "attendue".to_string()),
    );
    let copie_due = s.copie_recteur_due_le;
    let copie_le = s.copie_recteur_le;
    let jour = a_paris(s.debut).date();
    let vacants: Vec<String> = d
        .sieges_vacants
        .iter()
        .map(|v| {
            format!(
                "{} : {} sur {}",
                libelle(QUALITES_MEMBRE, &v.qualite),
                v.pourvus,
                v.attendus
            )
        })
        .collect();
    let manquantes = d.convocations_a_temps_manquantes.len();
    let complete = d.composition_complete;
    let consultatif = d.consultatif;
    let sieges = StoredValue::new(d.sieges.clone());
    let votes = StoredValue::new(d.votes.clone());
    let auditions = StoredValue::new(d.auditions.clone());
    let procedures = d.procedures.clone();
    view! {
        <EnTetePage
            surtitre="Conseil de discipline".to_string()
            titre=s.numero.clone()
            sous_titre=format!("{} · {} · {}", libelle_formation(&s.formation), date_heure_paris(s.debut), s.lieu)
        >
            <LienBouton href=RACINE variante=Variante::Secondaire>"Tâches du conseil"</LienBouton>
        </EnTetePage>
        <p>
            <Badge libelle=libelle_etat_seance(&s.etat) ton=TonEtat::Info/>
            {s.etat_motif.clone().map(|m| view! { <span class="texte-attenue">" · "{m}</span> })}
            {s.seconde_reunion.then_some(" · seconde réunion (délibère sans quorum)")}
            {consultatif.then_some(" · conseil consultatif : il rend un avis")}
        </p>
        <p class="texte-attenue">{format!(
            "Quorum : {}{}", d.quorum,
            s.presents.map(|p| format!(" · présents : {p}")).unwrap_or_default()
        )}</p>

        <section aria-labelledby="cd-composition">
            <h2 id="cd-composition" class="dis-titre-section">"Composition"</h2>
            {(!complete).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Composition incomplète".to_string()>
                    <ul>{vacants.into_iter().map(|v| view! { <li>{v}</li> }).collect_view()}</ul>
                </Alerte>
            })}
            <ul class="dis-personnes">
                {d.sieges.iter().map(|x| {
                    let etat = match (&x.deport_motif, x.present) {
                        (Some(m), _) => format!("écarté : {}", libelle(MOTIFS_DEPORT, m)),
                        (None, Some(true)) => "présent".to_string(),
                        (None, Some(false)) => "absent".to_string(),
                        (None, None) => "appelé".to_string(),
                    };
                    view! {
                        <li class="dis-personne">
                            <p><strong>{nom_siege(x)}</strong>{format!(" — {} — {etat}", libelle(QUALITES_MEMBRE, &x.qualite))}</p>
                            {x.deport_detail.clone().map(|t| view! { <p class="texte-attenue">{t}</p> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || (planifiee && gerer()).then(|| view! {
                <ComposerSeance seance=id jour=jour sieges=sieges.get_value() ecriture=ecriture/>
            })}
        </section>

        <section aria-labelledby="cd-convocations">
            <h2 id="cd-convocations" class="dis-titre-section">"Convocations"</h2>
            {(planifiee && manquantes > 0).then(|| view! {
                <Alerte niveau=Niveau::Avertissement
                    titre=format!("{manquantes} convocation(s) de parties sans date de remise à temps : la séance ne pourra pas s'ouvrir")/>
            })}
            <p class="texte-attenue">{format!("{} exemplaire(s). La preuve de remise se suit dans les remises.", d.convocations.len())}
                " "<a href="/web/discipline/remises">"Suivre les remises"</a></p>
            <ul class="dis-personnes">
                {d.convocations.iter().map(|x| view! {
                    <li class="dis-personne">{format!(
                        "{} ({}) — {} — {}{}",
                        x.nom.clone().unwrap_or_default(),
                        libelle_qualite(&x.qualite),
                        libelle_mode_remise(&x.mode),
                        libelle_etat_remise(&x.etat),
                        x.date_retenue.map(|t| format!(" — retenue : {}", date_heure_paris(t))).unwrap_or_default()
                    )}</li>
                }).collect_view()}
            </ul>
        </section>

        {procedures.into_iter().map(|p| view! {
            <ProcedureInscrite p=p seance=id ouverte=ouverte planifiee=planifiee consultatif=consultatif
                votes=votes auditions=auditions ecriture=ecriture/>
        }).collect_view()}

        {move || (planifiee && gerer()).then(|| view! {
            <Ouverture seance=id sieges=sieges.get_value() ecriture=ecriture/>
            <ReserveDirection><Report seance=id sieges=sieges.get_value() ecriture=ecriture reportee=reportee/></ReserveDirection>
        })}
        {move || (ouverte && gerer()).then(|| view! {
            <ReserveDirection><Report seance=id sieges=sieges.get_value() ecriture=ecriture reportee=reportee/></ReserveDirection>
        })}
        <div class="dis-actions">
            {move || ((planifiee || ouverte) && gerer()).then(|| view! { <ReserveDirection><Annulation seance=id ecriture=ecriture/></ReserveDirection> })}
            {ouverte.then(|| view! { <Cloture seance=id ecriture=ecriture/> })}
        </div>

        {pv.map(|t| {
            let signer = move |_| ecriture.lancer(async move {
                session::client().discipline_conseil_signer_pv(id).await.map(|_| "Procès-verbal signé.".to_string())
            });
            let envoyer = move |_| ecriture.lancer(async move {
                session::client().discipline_conseil_copie_recteur(id).await.map(|_| "Copie au recteur enregistrée.".to_string())
            });
            view! {
                <section aria-labelledby="cd-pv">
                    <h2 id="cd-pv" class="dis-titre-section">"Procès-verbal"</h2>
                    <p class="dis-recit">{t}</p>
                    <p class="texte-attenue">{signatures}</p>
                    {copie_due.map(|c| view! { <p class="texte-attenue">{format!(
                        "Copie au recteur due le {}{}", date_longue(c),
                        copie_le.map(|l| format!(" · envoyée le {}", date_heure_paris(l))).unwrap_or_default()
                    )}</p> })}
                    <div class="dis-actions">
                        {tenue.then(|| view! {
                            <Bouton variante=Variante::Primaire on_click=Callback::new(signer)>"Signer le procès-verbal"</Bouton>
                        })}
                        {(copie_due.is_some() && copie_le.is_none()).then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(envoyer)>"Noter la copie envoyée au recteur"</Bouton>
                        })}
                    </div>
                </section>
            }
        })}
    }
}

// ═══════════════════════════ Composition ═══════════════════════════

#[derive(Clone, Copy)]
struct Appel {
    membre: Uuid,
    appele: RwSignal<bool>,
    deport: RwSignal<String>,
    detail: RwSignal<String>,
}

#[component]
fn ComposerSeance(
    seance: Uuid,
    jour: chrono::NaiveDate,
    sieges: Vec<SiegeVue>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let membres = LocalResource::new(move || async move {
        session::client()
            .discipline_conseil_membres(Some(jour))
            .await
    });
    let sieges = StoredValue::new(sieges);
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Arrêter la composition"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Arrêter la composition".to_string() id=format!("cd-compo-{seance}")>
            <p>"Cochez les membres appelés (titulaires, ou suppléants à leur place). Le serveur écarte lui-même les incompatibilités."</p>
            {move || match membres.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des membres…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ListeAppel membres=l sieges=sieges.get_value() seance=seance ouvert=ouvert ecriture=ecriture/>
                }.into_any(),
            }}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn ListeAppel(
    membres: Vec<MembreVue>,
    sieges: Vec<SiegeVue>,
    seance: Uuid,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    // Le serveur complète la composition, il ne retire pas un siège : un membre déjà appelé s'écarte par un déport.
    let deja: Vec<Uuid> = sieges.iter().map(|s| s.membre_id).collect();
    let lignes: Vec<(MembreVue, Appel)> = membres
        .into_iter()
        .map(|m| {
            let siege = sieges.iter().find(|s| s.membre_id == m.id);
            // Un déport proposé par le serveur est recalculé par lui : il n'est pas renvoyé.
            let declare = siege.filter(|s| !s.deport_propose);
            let appel = Appel {
                membre: m.id,
                appele: RwSignal::new(siege.is_some()),
                deport: RwSignal::new(
                    declare
                        .and_then(|s| s.deport_motif.clone())
                        .unwrap_or_default(),
                ),
                detail: RwSignal::new(
                    declare
                        .and_then(|s| s.deport_detail.clone())
                        .unwrap_or_default(),
                ),
            };
            (m, appel)
        })
        .collect();
    let appels: StoredValue<Vec<Appel>> =
        StoredValue::new(lignes.iter().map(|(_, a)| *a).collect());
    let confirmer = move |_| {
        let corps: Vec<SiegeBody> = appels
            .get_value()
            .into_iter()
            .filter(|a| a.appele.get_untracked())
            .map(|a| SiegeBody {
                membre_id: a.membre,
                deport: texte(&a.deport.get_untracked()),
                deport_detail: texte(&a.detail.get_untracked()),
            })
            .collect();
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_composition(seance, &corps)
                .await
                .map(|_| "Composition arrêtée.".to_string())
        });
    };
    view! {
        <ul class="dis-personnes">
            {lignes.into_iter().map(|(m, a)| {
                let id = m.id;
                let nom = format!(
                    "{} — {} ({})",
                    m.nom.clone().unwrap_or_else(|| "Membre sans nom".to_string()),
                    libelle(QUALITES_MEMBRE, &m.qualite),
                    if m.titulaire { "titulaire" } else { "suppléant" }
                );
                view! {
                    <li class="dis-personne">
                        {if deja.contains(&id) {
                            view! { <p><strong>{nom}</strong>" · déjà appelé : pour l'écarter, déclarez un déport."</p> }.into_any()
                        } else {
                            view! { <Case id=format!("cd-appel-{id}") libelle=nom coche=a.appele/> }.into_any()
                        }}
                        {move || a.appele.get().then(|| view! {
                            <Selection id=format!("cd-deport-{id}") libelle="Déport déclaré".to_string() valeur=a.deport
                                options=avec_vide("Aucun", MOTIFS_DEPORT)/>
                            <ChampTexte id=format!("cd-deport-detail-{id}") libelle="Précision".to_string() valeur=a.detail/>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Arrêter la composition"</Bouton>
    }
}

// ═══════════════════════════ Ouverture, report, annulation, clôture ═══════════════════════════

/// Une case de présence par siège non écarté.
fn presences(sieges: Vec<SiegeVue>) -> Vec<(SiegeVue, RwSignal<bool>)> {
    sieges
        .into_iter()
        .filter(|s| s.deport_motif.is_none())
        .map(|s| (s, RwSignal::new(false)))
        .collect()
}

fn coches(cases: &[(Uuid, RwSignal<bool>)]) -> Vec<Uuid> {
    cases
        .iter()
        .filter(|(_, c)| c.get_untracked())
        .map(|(id, _)| *id)
        .collect()
}

#[component]
fn Ouverture(seance: Uuid, sieges: Vec<SiegeVue>, ecriture: Ecriture) -> impl IntoView {
    let lignes = presences(sieges);
    let cases: StoredValue<Vec<(Uuid, RwSignal<bool>)>> =
        StoredValue::new(lignes.iter().map(|(s, c)| (s.id, *c)).collect());
    let secretaire = RwSignal::new(String::new());
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            lignes
                .iter()
                .map(|(s, _)| (s.user_id.to_string(), nom_siege(s))),
        )
        .collect();
    let ouvrir = move |_| {
        let Ok(qui) = Uuid::parse_str(&secretaire.get()) else {
            ecriture
                .erreur
                .set(Some("Désignez le secrétaire de séance.".to_string()));
            return;
        };
        let presents = coches(&cases.get_value());
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_ouvrir(seance, qui, &presents)
                .await
                .map(|_| "Séance ouverte.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="cd-ouverture">
            <h2 id="cd-ouverture" class="dis-titre-section">"Ouvrir la séance"</h2>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Membres présents"</legend>
                {lignes.into_iter().map(|(s, c)| view! {
                    <Case id=format!("cd-present-{}", s.id) libelle=nom_siege(&s) coche=c/>
                }).collect_view()}
            </fieldset>
            <Selection id="cd-secretaire".to_string() libelle="Secrétaire de séance (parmi les présents)".to_string()
                valeur=secretaire options=choix/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(ouvrir)>"Ouvrir la séance"</Bouton>
        </section>
    }
}

#[component]
fn Report(
    seance: Uuid,
    sieges: Vec<SiegeVue>,
    ecriture: Ecriture,
    reportee: RwSignal<Option<SeanceVue>>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new("autre".to_string());
    let detail = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let urgence = RwSignal::new(String::new());
    let lignes = presences(sieges);
    let cases: StoredValue<Vec<(Uuid, RwSignal<bool>)>> =
        StoredValue::new(lignes.iter().map(|(s, c)| (s.id, *c)).collect());
    let confirmer = move |_| {
        let quand = match instant(&debut.get()) {
            Ok(q) => q,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let quorum = motif.get() == "quorum";
        let b = ReportBody {
            motif: motif.get(),
            detail: detail.get().trim().to_string(),
            debut: quand,
            lieu: texte(&lieu.get()),
            presents: if quorum {
                coches(&cases.get_value())
            } else {
                Vec::new()
            },
            urgence_motif: texte(&urgence.get()),
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_reporter(seance, &b)
                .await
                .map(|s| {
                    reportee.set(Some(s));
                    "Séance reportée.".to_string()
                })
        });
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Reporter la séance"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Reporter la séance".to_string() id=format!("cd-report-{seance}")>
            <Selection id=format!("cd-report-motif-{seance}") libelle="Raison".to_string() valeur=motif
                options=options(&[("autre", "Demande de la famille ou autre raison"), ("quorum", "Quorum non atteint")])/>
            <ZoneTexte id=format!("cd-report-detail-{seance}") libelle="Précision".to_string() valeur=detail requis=true/>
            <ChampTexte id=format!("cd-report-debut-{seance}") libelle="Nouvelle date et heure".to_string() valeur=debut
                genre="datetime-local" requis=true/>
            <ChampTexte id=format!("cd-report-lieu-{seance}") libelle="Lieu (vide : inchangé)".to_string() valeur=lieu/>
            <ZoneTexte id=format!("cd-report-urgence-{seance}") libelle="Urgence motivée (délai plus court)".to_string()
                valeur=urgence/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Présents constatés (report faute de quorum)"</legend>
                {lignes.into_iter().map(|(s, c)| view! {
                    <Case id=format!("cd-report-present-{}", s.id) libelle=nom_siege(&s) coche=c/>
                }).collect_view()}
            </fieldset>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Reporter"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Annulation(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let confirmer = move |_| {
        let m = motif.get().trim().to_string();
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_annuler(seance, &m)
                .await
                .map(|_| "Séance annulée.".to_string())
        });
    };
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>"Annuler la séance"</Bouton>
        <Dialogue ouvert=ouvert titre="Annuler la séance".to_string() id=format!("cd-annul-{seance}")>
            <p>"Les procédures sont retirées de la séance et pourront être inscrites à une autre."</p>
            <ZoneTexte id=format!("cd-annul-motif-{seance}") libelle="Motif".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Annuler la séance"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Cloture(seance: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let confirmer = move |_| {
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_clore(seance)
                .await
                .map(|_| "Séance close : le procès-verbal est rédigé.".to_string())
        });
    };
    view! {
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Clore la séance"</Bouton>
        <Dialogue ouvert=ouvert titre="Clore la séance".to_string() id=format!("cd-cloture-{seance}")>
            <p>"Le procès-verbal est rédigé à la clôture ; il n'y aura plus d'audition ni de vote."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Clore"</Bouton>
            </div>
        </Dialogue>
    }
}

// ═══════════════════════════ Par procédure ═══════════════════════════

fn libelle_vote(v: &VoteVue) -> String {
    format!(
        "Tour {} : {} — {} pour, {} contre, {} blancs ou nuls{} — {}",
        v.tour,
        v.proposition,
        v.pour,
        v.contre,
        v.blancs_nuls,
        if v.preponderante {
            ", voix prépondérante du président"
        } else {
            ""
        },
        if v.adoptee { "adoptée" } else { "rejetée" }
    )
}

#[component]
#[allow(clippy::too_many_arguments)]
fn ProcedureInscrite(
    p: InscriptionVue,
    seance: Uuid,
    ouverte: bool,
    planifiee: bool,
    consultatif: bool,
    votes: StoredValue<Vec<VoteVue>>,
    auditions: StoredValue<Vec<ent_web_api::discipline_d5::AuditionVue>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let pid = p.procedure_id;
    let attente = p.issue.is_none();
    let les_votes: Vec<VoteVue> = votes
        .get_value()
        .into_iter()
        .filter(|v| v.procedure_id == pid)
        .collect();
    let les_auditions = auditions
        .get_value()
        .into_iter()
        .filter(|a| a.procedure_id == pid)
        .collect::<Vec<_>>();
    let adoptes: Vec<VoteVue> = les_votes.iter().filter(|v| v.adoptee).cloned().collect();
    let titre_id = format!("cd-proc-titre-{pid}");
    let titre_ref = titre_id.clone();
    view! {
        <section class="classe-section" aria-labelledby=titre_ref>
            <h2 id=titre_id class="dis-titre-section">{format!("Procédure {}", p.numero)}" · "<NomEleve eleve=p.eleve_id/></h2>
            <p>
                {(!attente).then(|| view! { <Badge libelle="Tranchée par cette séance".to_string() ton=TonEtat::Ok/>" " })}
                <a href=lien_procedure_conseil(pid)>"Procédure et suites"</a>" · "
                <a href=format!("{}/dossier/{pid}", lien_seance(seance))>"Dossier des membres"</a>
            </p>
            <h3>"Auditions"</h3>
            <ul class="dis-personnes">
                {les_auditions.into_iter().map(|a| {
                    let qui = a.nom.clone().unwrap_or_default();
                    let dit = if a.silence { "A choisi de se taire.".to_string() } else { a.resume.clone().unwrap_or_default() };
                    view! {
                        <li class="dis-personne">
                            <p><strong>{libelle(QUALITES_AUDITION, &a.qualite)}</strong>" "{qui}</p>
                            <p class="dis-recit">{dit}</p>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <h3>"Votes à bulletin secret"</h3>
            <ul>{les_votes.iter().map(|v| view! { <li>{libelle_vote(v)}</li> }).collect_view()}</ul>
            {(planifiee && attente).then(|| view! { <Convocation seance=seance procedure=pid ecriture=ecriture/> })}
            {(ouverte && attente).then(|| view! {
                <div class="dis-actions">
                    <Audition seance=seance procedure=pid ecriture=ecriture/>
                    <Vote seance=seance procedure=pid ecriture=ecriture/>
                    {if consultatif {
                        view! { <Avis seance=seance procedure=pid adoptes=adoptes ecriture=ecriture/> }.into_any()
                    } else {
                        view! { <ReserveDirection><Decision seance=seance procedure=pid adoptes=adoptes.clone() ecriture=ecriture/></ReserveDirection> }.into_any()
                    }}
                </div>
            })}
        </section>
    }
}

#[component]
fn Convocation(seance: Uuid, procedure: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let parties = RwSignal::new("recommande".to_string());
    let membres = RwSignal::new("courriel".to_string());
    let temoins = RwSignal::new(Vec::<(Uuid, String)>::new());
    let confirmer = move |_| {
        let b = ConvocationBody {
            procedure_id: procedure,
            mode_parties: parties.get(),
            mode_membres: membres.get(),
            temoins: temoins.get().into_iter().map(|(id, _)| id).collect(),
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_convoquer(seance, &b)
                .await
                .map(|l| format!("Convocations émises : {} exemplaire(s).", l.len()))
        });
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Convoquer"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Convoquer au conseil".to_string() id=format!("cd-conv-{procedure}")>
            <p>"L'élève, ses représentants et la personne qui l'assiste, les membres qui siègent et les témoins sont convoqués."</p>
            <Selection id=format!("cd-conv-parties-{procedure}") libelle="Élève et famille".to_string() valeur=parties
                options=options(MODES_PARTIES)/>
            <Selection id=format!("cd-conv-membres-{procedure}") libelle="Membres et témoins".to_string() valeur=membres
                options=options(MODES_MEMBRES)/>
            <RecherchePersonnel id=format!("cd-conv-temoin-{procedure}") libelle="Ajouter un témoin (personnel)" action="Citer"
                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| temoins.update(|l| {
                    if !l.iter().any(|(x, _)| *x == id) {
                        l.push((id, nom));
                    }
                }))/>
            <ul>{move || temoins.get().into_iter().map(|(_, n)| view! { <li>{format!("Témoin : {n}")}</li> }).collect_view()}</ul>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Émettre les convocations"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Audition(seance: Uuid, procedure: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let qualite = RwSignal::new("eleve".to_string());
    let nom = RwSignal::new(String::new());
    let resume = RwSignal::new(String::new());
    let silence = RwSignal::new(false);
    let confirmer = move |_| {
        let b = AuditionBody {
            procedure_id: procedure,
            qualite: qualite.get(),
            user_id: None,
            libelle: texte(&nom.get()),
            resume: texte(&resume.get()),
            silence: silence.get(),
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_auditionner(seance, &b)
                .await
                .map(|_| {
                    nom.set(String::new());
                    resume.set(String::new());
                    "Audition consignée.".to_string()
                })
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Consigner une audition"</Bouton>
        <Dialogue ouvert=ouvert titre="Audition".to_string() id=format!("cd-aud-{procedure}")>
            <Selection id=format!("cd-aud-qualite-{procedure}") libelle="Personne entendue".to_string() valeur=qualite
                options=options(QUALITES_AUDITION)/>
            <ChampTexte id=format!("cd-aud-nom-{procedure}") libelle="Nom (facultatif)".to_string() valeur=nom/>
            <ZoneTexte id=format!("cd-aud-resume-{procedure}") libelle="Résumé".to_string() valeur=resume/>
            <Case id=format!("cd-aud-silence-{procedure}") libelle="L'élève use de son droit de se taire".to_string() coche=silence/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Consigner"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Vote(seance: Uuid, procedure: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let categorie = RwSignal::new(String::new());
    let duree = RwSignal::new(String::new());
    let sursis = RwSignal::new(false);
    let pour = RwSignal::new(String::new());
    let contre = RwSignal::new(String::new());
    let blancs = RwSignal::new("0".to_string());
    let voix = RwSignal::new(String::new());
    let confirmer = move |_| {
        let corps = (|| -> Result<_, &'static str> {
            if categorie.get().is_empty() {
                return Err("Choisissez la sanction proposée.");
            }
            Ok(VoteBody {
                procedure_id: procedure,
                categorie: categorie.get(),
                duree_jours: nombre_optionnel(&duree.get())?,
                avec_sursis: sursis.get(),
                pour: nombre_optionnel(&pour.get())?.ok_or("Saisissez les voix pour.")?,
                contre: nombre_optionnel(&contre.get())?.ok_or("Saisissez les voix contre.")?,
                blancs_nuls: nombre_optionnel(&blancs.get())?.unwrap_or(0),
                preponderante_pour: match voix.get().as_str() {
                    "pour" => Some(true),
                    "contre" => Some(false),
                    _ => None,
                },
            })
        })();
        match corps {
            Ok(b) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .discipline_conseil_voter(seance, &b)
                        .await
                        .map(|v| {
                            let issue = if v.adoptee { "adoptée" } else { "rejetée" };
                            format!("Vote enregistré : proposition {issue}.")
                        })
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Enregistrer un vote"</Bouton>
        <Dialogue ouvert=ouvert titre="Vote à bulletin secret".to_string() id=format!("cd-vote-{procedure}")>
            <p>"Seuls les comptes sont saisis. Un tour enregistré ne se modifie pas."</p>
            <Selection id=format!("cd-vote-cat-{procedure}") libelle="Sanction proposée".to_string() valeur=categorie
                options=avec_vide("Choisir…", CATEGORIES_SANCTION)/>
            <ChampTexte id=format!("cd-vote-duree-{procedure}") libelle="Durée en jours (exclusion temporaire)".to_string()
                valeur=duree genre="number"/>
            <Case id=format!("cd-vote-sursis-{procedure}") libelle="Avec sursis".to_string() coche=sursis/>
            <ChampTexte id=format!("cd-vote-pour-{procedure}") libelle="Pour".to_string() valeur=pour genre="number" requis=true/>
            <ChampTexte id=format!("cd-vote-contre-{procedure}") libelle="Contre".to_string() valeur=contre genre="number" requis=true/>
            <ChampTexte id=format!("cd-vote-blancs-{procedure}") libelle="Blancs ou nuls".to_string() valeur=blancs genre="number"/>
            <Selection id=format!("cd-vote-voix-{procedure}") libelle="En cas de partage".to_string() valeur=voix options=options(VOIX)/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
    }
}

fn choix_votes(sans: &str, adoptes: &[VoteVue]) -> Vec<(String, String)> {
    std::iter::once((String::new(), sans.to_string()))
        .chain(
            adoptes
                .iter()
                .map(|v| (v.id.to_string(), v.proposition.clone())),
        )
        .collect()
}

#[component]
fn Decision(
    seance: Uuid,
    procedure: Uuid,
    adoptes: Vec<VoteVue>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let vote = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let remise = RwSignal::new(false);
    let champs = ChampsSanction::nouveau();
    let choix = choix_votes("Aucune sanction", &adoptes);
    let adoptes = StoredValue::new(adoptes);
    let confirmer = move |_| {
        let choisi = adoptes
            .get_value()
            .into_iter()
            .find(|v| v.id.to_string() == vote.get());
        let sanction = match &choisi {
            Some(v) => match champs.corps(Some((v.categorie.clone(), v.duree_jours))) {
                Ok(c) => Some(c),
                Err(m) => {
                    ecriture.erreur.set(Some(m.to_string()));
                    return;
                }
            },
            None => None,
        };
        let b = DecisionConseilBody {
            procedure_id: procedure,
            vote_id: choisi.map(|v| v.id),
            motif_sans_sanction: if sanction.is_none() {
                texte(&motif.get())
            } else {
                None
            },
            sanction,
            remise_en_seance: remise.get(),
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_decider(seance, &b)
                .await
                .map(|d| {
                    let autorite = if d.autorite_a_informer {
                        " L'autorité académique est à informer."
                    } else {
                        ""
                    };
                    format!(
                        "Décision enregistrée : {} exemplaire(s) à notifier.{autorite}",
                        d.exemplaires.len()
                    )
                })
        });
    };
    view! {
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Décider"</Bouton>
        <Dialogue ouvert=ouvert titre="Décision du conseil".to_string() id=format!("cd-dec-{procedure}")>
            <p>"La décision est notifiée par recommandé le jour même. Elle ne se modifie pas."</p>
            <Selection id=format!("cd-dec-vote-{procedure}") libelle="Proposition adoptée au vote".to_string() valeur=vote
                options=choix/>
            {move || if vote.get().is_empty() {
                view! {
                    <ZoneTexte id=format!("cd-dec-motif-{procedure}") libelle="Motif de l'absence de sanction".to_string()
                        valeur=motif requis=true/>
                }.into_any()
            } else {
                view! {
                    <FormulaireSanction prefixe=format!("cd-dec-{procedure}-s") champs=champs avec_categorie=false/>
                    <Case id=format!("cd-dec-remise-{procedure}") libelle="Décision aussi remise en main propre en séance".to_string()
                        coche=remise/>
                }.into_any()
            }}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Prononcer et notifier"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Avis(seance: Uuid, procedure: Uuid, adoptes: Vec<VoteVue>, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let vote = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let choix = choix_votes("Aucune sanction proposée", &adoptes);
    let confirmer = move |_| {
        let vote_id = Uuid::parse_str(&vote.get()).ok();
        let b = AvisBody {
            procedure_id: procedure,
            vote_id,
            motif_sans_sanction: if vote_id.is_none() {
                texte(&motif.get())
            } else {
                None
            },
        };
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_conseil_avis(seance, &b)
                .await
                .map(|_| {
                    "Avis du conseil enregistré : la décision revient au chef d'établissement."
                        .to_string()
                })
        });
    };
    view! {
        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Rendre l'avis"</Bouton>
        <Dialogue ouvert=ouvert titre="Avis du conseil".to_string() id=format!("cd-avis-{procedure}")>
            <Selection id=format!("cd-avis-vote-{procedure}") libelle="Proposition adoptée au vote".to_string() valeur=vote
                options=choix/>
            {move || vote.get().is_empty().then(|| view! {
                <ZoneTexte id=format!("cd-avis-motif-{procedure}") libelle="Motif de l'avis sans sanction".to_string()
                    valeur=motif requis=true/>
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Enregistrer l'avis"</Bouton>
            </div>
        </Dialogue>
    }
}
