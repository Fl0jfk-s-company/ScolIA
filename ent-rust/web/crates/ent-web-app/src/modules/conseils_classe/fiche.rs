//! Fiche d'un conseil : ce qu'elle montre dépend de l'état du conseil et de la place de la personne.

use ent_types::conseils::*;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::*;
use super::{options, ton_etat};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageConseilClasse() -> impl IntoView {
    let p = use_params_map();
    let id = Memo::new(move |_| {
        p.with(|p| p.get("id"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    view! {
        <Title text="Conseil de classe"/>
        {move || match id.get() {
            Some(c) => view! { <Fiche conseil=c/> }.into_any(),
            None => view! { <EtatVide titre="Conseil introuvable" message="Ouvrez le conseil depuis la liste."/> }.into_any(),
        }}
    }
}

/// Tout ce que la fiche affiche, chargé en une fois ; les parties réservées restent vides si le serveur les refuse.
#[derive(Clone)]
struct Donnees {
    fiche: FicheConseilDto,
    avis: Vec<AvisDto>,
    a_discuter: Vec<EleveADiscuterDto>,
    examens: Vec<ExamenDto>,
    pv: Option<PvApercuDto>,
    synthese: Option<SyntheseDelegueDto>,
}

async fn charger(id: Uuid) -> Result<Donnees, ent_web_api::ApiError> {
    let c = session::client();
    let fiche = c.conseil_fiche(id).await?;
    let etat = fiche.conseil.etat.clone();
    let seance = fiche.preside || fiche.secretaire_de_seance;
    let apres_preparation = etat != "planifie" && etat != "annule";
    let (mut avis, mut a_discuter) = (Vec::new(), Vec::new());
    if fiche.peut_preparer && apres_preparation {
        avis = c.conseil_avis(id).await?;
        a_discuter = c.conseil_a_discuter(id).await?;
    }
    let mut examens = Vec::new();
    let mut pv = None;
    let mut synthese = None;
    if seance && matches!(etat.as_str(), "en_seance" | "reouvert" | "tenu" | "clos") {
        examens = c.conseil_examens(id).await?;
    }
    if seance && matches!(etat.as_str(), "tenu" | "clos") {
        pv = Some(c.conseil_pv(id).await?);
        // Absente tant que personne ne l'a rédigée.
        synthese = c.conseil_synthese(id).await.ok();
    }
    Ok(Donnees {
        fiche,
        avis,
        a_discuter,
        examens,
        pv,
        synthese,
    })
}

#[component]
fn Fiche(conseil: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || charger(conseil));
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement du conseil…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Contenu d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(d: Donnees, ecriture: Ecriture) -> impl IntoView {
    let f = d.fiche.clone();
    let c = f.conseil.clone();
    let etat = c.etat.clone();
    let salle = c
        .salle
        .clone()
        .map(|s| format!(" · {s}"))
        .unwrap_or_default();
    let secretaire = f
        .secretaire
        .clone()
        .map(|s| format!(" · Secrétaire : {s}"))
        .unwrap_or_default();
    let modifiable = matches!(etat.as_str(), "planifie" | "prepare");
    view! {
        <EnTetePage
            surtitre="Conseil de classe".to_string()
            titre=format!("{} · {}", c.classe, c.periode)
            sous_titre=format!("{}{salle} · Présidence : {}{secretaire}", c.debut_local, c.president)
        />
        <p>
            <Badge libelle=libelle_etat(&etat) ton=ton_etat(&etat)/>
            " "<a href=RACINE>"Tous les conseils"</a>
            // Les pages des évaluations attendent la période de notes, pas la période de l'année.
            {f.periode_de_notes_id.map(|p| view! {
                " · "<a href=format!("/web/evaluations/classes/{}?periode={p}", f.classe_id)>"Moyennes de la classe"</a>
                {matches!(etat.as_str(), "tenu" | "clos").then(|| view! {
                    " · "<a href=format!("/web/evaluations/bulletins?classe={}&periode={p}", f.classe_id)>"Bulletins et livrets"</a>
                })}
            })}
        </p>
        <crate::modules::instances_suite::DeleguesClasse classe=f.classe_id/>
        <Gestes f=f.clone() ecriture=ecriture/>
        {(modifiable && f.peut_planifier).then(|| view! { <Organisation f=f.clone() ecriture=ecriture/> })}
        <Participants f=f.clone() ecriture=ecriture/>
        {(etat != "planifie" && etat != "annule" && !f.eleves.is_empty()).then(|| view! { <Eleves d=d.clone() ecriture=ecriture/> })}
        {(etat == "planifie" && !f.eleves.is_empty()).then(|| view! {
            <p class="texte-attenue">{format!("{} élève(s). Les avis se déposent dès que la préparation est ouverte.", f.eleves.len())}</p>
        })}
        {d.pv.clone().map(|pv| view! { <Proces d=d.clone() pv=pv ecriture=ecriture/> })}
    }
}

/// Le geste qui fait avancer le conseil, selon son état.
#[component]
fn Gestes(f: FicheConseilDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.conseil.id;
    let etat = f.conseil.etat.clone();
    let confirmer = RwSignal::new(false);
    let ouvrir_prep = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().conseil_ouvrir_preparation(id).await?;
            Ok("Préparation ouverte : les professeurs peuvent déposer leurs avis.".into())
        })
    });
    let ouvrir_seance = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().conseil_ouvrir_seance(id).await?;
            Ok("Séance ouverte.".into())
        })
    });
    let cloturer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().conseil_cloturer(id).await?;
            Ok("Conseil tenu : les examens sont figés.".into())
        })
    });
    let seance = f.preside || f.secretaire_de_seance;
    view! {
        <div class="eva-actions">
            {(etat == "planifie" && f.peut_planifier).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir_prep>"Ouvrir la préparation"</Bouton>
            })}
            {(etat == "prepare" && seance).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir_seance>"Ouvrir la séance"</Bouton>
            })}
            {(etat == "tenu" && f.peut_deleguer && !f.eleves.is_empty()).then(|| view! { <Reouvrir f=f.clone() ecriture=ecriture/> })}
            {(etat == "reouvert").then(|| view! {
                <p>{format!("Conseil rouvert jusqu'au {} : {} élève(s) concerné(s).", f.rouvert_jusqu_au.clone().unwrap_or_default(), f.rouvert_eleves.len())}</p>
                {f.peut_deleguer.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().conseil_refermer(id).await?;
                        Ok("Conseil refermé ; les bulletins déjà générés sont à refaire.".into())
                    }))>"Refermer le conseil"</Bouton>
                })}
            })}
            {(etat == "en_seance" && f.preside).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Clôturer le conseil"</Bouton>
                <Confirmation
                    ouvert=confirmer
                    id="cc-cloturer"
                    titre="Clôturer le conseil ?"
                    message="Tous les élèves doivent être examinés. Après la clôture, les examens ne se modifient plus et les bulletins les reprennent."
                    libelle_confirmer="Clôturer"
                    on_confirmer=cloturer
                />
            })}
        </div>
    }
}

/// BUL-170 : rouvrir un conseil tenu pour quelques élèves, avec motif et délai.
#[component]
fn Reouvrir(f: FicheConseilDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.conseil.id;
    let motif = RwSignal::new(String::new());
    let heures = RwSignal::new("48".to_string());
    let choix: Vec<(Uuid, String, RwSignal<bool>)> = f
        .eleves
        .iter()
        .map(|e| (e.eleve_id, e.nom.clone(), RwSignal::new(false)))
        .collect();
    let memoire = StoredValue::new(choix.clone());
    let rouvrir = Callback::new(move |_| {
        let body = ReouvertureDto {
            motif: motif.get_untracked(),
            heures: heures.get_untracked().trim().parse().ok(),
            eleve_ids: memoire
                .get_value()
                .into_iter()
                .filter(|c| c.2.get_untracked())
                .map(|c| c.0)
                .collect(),
        };
        ecriture.lancer(async move {
            session::client().conseil_rouvrir(id, &body).await?;
            Ok(
                "Conseil rouvert : corrigez les examens des élèves choisis, puis refermez-le."
                    .into(),
            )
        });
    });
    view! {
        <details class="eva-details">
            <summary>"Rouvrir le conseil"</summary>
            <ChampTexte id="cc-reouv-motif" libelle="Motif" valeur=motif/>
            <ChampTexte id="cc-reouv-heures" libelle="Délai en heures" genre="number" valeur=heures/>
            <fieldset class="pile">
                <legend>"Élèves concernés"</legend>
                {choix.into_iter().map(|(_, nom, coche)| view! {
                    <label><input type="checkbox" on:change=move |ev| coche.set(event_target_checked(&ev))/>" "{nom}</label>
                }).collect_view()}
            </fieldset>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=rouvrir>"Rouvrir"</Bouton>
        </details>
    }
}

/// Report, annulation, convocations et délégation, tant que la séance n'est pas ouverte.
#[component]
fn Organisation(f: FicheConseilDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.conseil.id;
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("17:00".to_string());
    let motif = RwSignal::new(String::new());
    let personne = RwSignal::new(String::new());
    let role = RwSignal::new("cpe".to_string());
    let delegue = RwSignal::new(String::new());
    let choix = options(&f.personnel, "Choisir…");
    let choix2 = choix.clone();
    let annuler_ouvert = RwSignal::new(false);
    let reporter = Callback::new(move |_| {
        let (Ok(jour), Ok(heure)) = (
            jour.get_untracked().parse(),
            chrono::NaiveTime::parse_from_str(&heure.get_untracked(), "%H:%M"),
        ) else {
            ecriture
                .erreur
                .set(Some("Saisissez la nouvelle date et l'heure.".into()));
            return;
        };
        let body = ReporterBody {
            jour,
            heure,
            salle_id: None,
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().conseil_reporter(id, &body).await?;
            Ok("Conseil reporté.".into())
        });
    });
    let annuler = Callback::new(move |_| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().conseil_annuler(id, &m).await?;
            Ok("Conseil annulé.".into())
        });
    });
    let convoquer = Callback::new(move |_| {
        let Ok(user_id) = Uuid::parse_str(&personne.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez la personne à convoquer.".into()));
            return;
        };
        let body = ParticipantSaisieDto {
            user_id,
            role: role.get_untracked(),
            eleve_cas_id: None,
        };
        ecriture.lancer(async move {
            session::client()
                .conseil_ajouter_participant(id, &body)
                .await?;
            Ok("Personne convoquée.".into())
        });
    });
    let deleguer = Callback::new(move |_| {
        let Ok(delegue_user_id) = Uuid::parse_str(&delegue.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez qui présidera.".into()));
            return;
        };
        let body = DelegationBody {
            delegue_user_id,
            motif: "Présidence déléguée".into(),
        };
        ecriture.lancer(async move {
            session::client().conseil_deleguer(id, &body).await?;
            Ok("Présidence déléguée jusqu'au lendemain du conseil.".into())
        });
    });
    let recalculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().conseil_recalculer(id).await?;
            Ok("Professeurs de la classe convoqués.".into())
        })
    });
    let roles: Vec<(String, String)> = ROLES
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let id_conseil = f.conseil.id;
    let envoyer_convocations = Callback::new(move |_| {
        ecriture.lancer(async move {
            let c = session::client()
                .conseil_classe_convoquer(id_conseil)
                .await?;
            Ok(format!("{} personne(s) convoquée(s).", c.personnes))
        });
    });
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer_convocations>"Envoyer les convocations"</Bouton>
        <details class="eva-details">
            <summary>"Organisation : convoquer, déléguer, reporter, annuler"</summary>
            <div class="eva-formulaire">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=recalculer>"Convoquer les professeurs de la classe"</Bouton>
                <Selection id="cc-personne" libelle="Autre personne" valeur=personne options=choix/>
                <Selection id="cc-role" libelle="En tant que" valeur=role options=roles/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=convoquer>"Convoquer"</Bouton>
            </div>
            {f.peut_deleguer.then(|| view! {
                <div class="eva-formulaire">
                    <Selection id="cc-delegue" libelle="Déléguer la présidence à" valeur=delegue options=choix2/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=deleguer>"Déléguer"</Bouton>
                </div>
            })}
            <div class="eva-formulaire">
                <ChampTexte id="cc-rjour" libelle="Nouvelle date" genre="date" valeur=jour/>
                <ChampTexte id="cc-rheure" libelle="Nouvelle heure" genre="time" valeur=heure/>
                <ChampTexte id="cc-motif" libelle="Motif du report ou de l'annulation" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=reporter>"Reporter"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| annuler_ouvert.set(true))>"Annuler le conseil"</Bouton>
                <Confirmation ouvert=annuler_ouvert id="cc-annuler" titre="Annuler ce conseil ?" message="Cette annulation est définitive." libelle_confirmer="Annuler le conseil" libelle_annuler="Revenir" danger=true on_confirmer=annuler/>
            </div>
        </details>
    }
}

#[component]
fn Participants(f: FicheConseilDto, ecriture: Ecriture) -> impl IntoView {
    let id = f.conseil.id;
    let emarge = f.conseil.etat == "en_seance" && (f.preside || f.secretaire_de_seance);
    let n = f.participants.len();
    view! {
        <details class="eva-details" open=emarge>
            <summary>{format!("Participants ({n})")}</summary>
            <ul class="jvs-liste">
                {f.participants.into_iter().enumerate().map(|(i, p)| {
                    let presence = RwSignal::new(p.presence.clone());
                    let user_id = p.user_id;
                    let delegue = p.role.starts_with("delegue_");
                    let confidentialite = RwSignal::new(p.confidentialite_acceptee);
                    let noter = Callback::new(move |_| {
                        let body = EmargementDto {
                            user_id,
                            presence: presence.get_untracked(),
                            confidentialite: delegue && confidentialite.get_untracked(),
                        };
                        ecriture.lancer(async move {
                            session::client().conseil_emarger(id, &body).await?;
                            Ok("Présence notée.".into())
                        });
                    });
                    let choix: Vec<(String, String)> = std::iter::once((p.presence.clone(), libelle(&PRESENCES, &p.presence)))
                        .filter(|(c, _)| !PRESENCES.iter().any(|(k, _)| k == c))
                        .chain(PRESENCES.iter().map(|(a, b)| (a.to_string(), b.to_string())))
                        .collect();
                    view! {
                        <li class="jvs-ligne">
                            <span>{p.nom.clone()}</span>
                            <span class="texte-attenue">{libelle_role(&p.role)}</span>
                            {(delegue && p.confidentialite_acceptee).then(|| view! { <Badge libelle="Confidentialité acceptée" ton=TonEtat::Ok/> })}
                            {if emarge {
                                view! {
                                    <Selection id=format!("cc-pres-{i}") libelle=format!("Présence de {}", p.nom) valeur=presence options=choix/>
                                    {delegue.then(|| view! { <Case id=format!("cc-conf-{i}") libelle="Obligation de confidentialité rappelée et acceptée" coche=confidentialite/> })}
                                    <Bouton variante=Variante::Discret on_click=noter>"Noter"</Bouton>
                                }.into_any()
                            } else {
                                PRESENCES.iter().find(|(k, _)| *k == p.presence).map(|(_, l)| view! { <Badge libelle=*l ton=TonEtat::Neutre/> }).into_any()
                            }}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </details>
    }
}

#[component]
fn Eleves(d: Donnees, ecriture: Ecriture) -> impl IntoView {
    let f = d.fiche.clone();
    let id = f.conseil.id;
    let etat = f.conseil.etat.clone();
    let en_seance = etat == "en_seance";
    let restants: Vec<Uuid> = f
        .eleves
        .iter()
        .map(|e| e.eleve_id)
        .filter(|e| {
            !d.examens
                .iter()
                .any(|x| x.eleve_id == *e && x.etat == "arrete")
        })
        .collect();
    let examines = f.eleves.len() - restants.len();
    let total = f.eleves.len();
    let nb_restants = restants.len();
    let lot_ouvert = RwSignal::new(false);
    let en_lot = Callback::new(move |_| {
        let body = ArretEnLotDto {
            eleve_ids: restants.clone(),
        };
        ecriture.lancer(async move {
            let n = session::client().conseil_arreter_en_lot(id, &body).await?;
            Ok(format!("{n} élève(s) examiné(s) sans remarque."))
        });
    });
    // Les élèves marqués « à discuter » passent en tête, l'ordre alphabétique est gardé ensuite.
    let mut eleves = f.eleves.clone();
    eleves.sort_by_key(|e| !d.a_discuter.iter().any(|m| m.eleve_id == e.eleve_id));
    let seance_lisible = f.preside || f.secretaire_de_seance;
    let projetee = RwSignal::new(false);
    view! {
        <h2>"Élèves"</h2>
        {(en_seance && f.preside).then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| projetee.update(|p| *p = !*p))>
                {move || if projetee.get() { "Revenir à la vue complète" } else { "Vue projetée (masque les avis et les absences)" }}
            </Bouton>
        })}
        {(seance_lisible && etat != "prepare").then(|| view! { <p>{format!("{examines} élève(s) examiné(s) sur {total}.")}</p> })}
        {(en_seance && f.preside && nb_restants > 0).then(|| view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lot_ouvert.set(true))>
                {format!("Examiner sans remarque les {nb_restants} restants")}
            </Bouton>
            <Confirmation ouvert=lot_ouvert id="cc-lot" titre="Examiner sans remarque ?" message="Ces élèves n'auront ni appréciation du conseil ni mention. Vous pourrez encore les reprendre un par un avant la clôture." libelle_confirmer="Examiner" on_confirmer=en_lot/>
        })}
        <ul class="jvs-liste eva-conseil" class:eva-conseil--projetee=move || projetee.get()>
            {eleves.into_iter().map(|e| {
                let examen = d.examens.iter().find(|x| x.eleve_id == e.eleve_id).cloned();
                let marque = d.a_discuter.iter().find(|x| x.eleve_id == e.eleve_id).cloned();
                let avis: Vec<AvisDto> = d.avis.iter().filter(|a| a.eleve_id == e.eleve_id).cloned().collect();
                view! { <Eleve f=f.clone() e=e examen=examen marque=marque avis=avis ecriture=ecriture/> }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Eleve(
    f: FicheConseilDto,
    e: EleveConseilDto,
    examen: Option<ExamenDto>,
    marque: Option<EleveADiscuterDto>,
    avis: Vec<AvisDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = f.conseil.id;
    let eleve_id = e.eleve_id;
    let prefixe = eleve_id.simple().to_string();
    let etat = f.conseil.etat.clone();
    let preparation = etat == "prepare" && f.peut_preparer;
    let examinable = (etat == "en_seance"
        || (etat == "reouvert" && f.rouvert_eleves.contains(&eleve_id)))
        && f.preside;
    let nom_auteur = {
        let participants = f.participants.clone();
        move |u: Uuid| {
            participants
                .iter()
                .find(|p| p.user_id == u)
                .map(|p| p.nom.clone())
                .unwrap_or_else(|| "Un membre du conseil".into())
        }
    };
    let miens: Vec<AvisDto> = avis
        .iter()
        .filter(|a| a.auteur_user_id == f.moi)
        .cloned()
        .collect();
    let examine = examen.as_ref().is_some_and(|x| x.etat == "arrete");
    let proposees: Vec<String> = f
        .mentions
        .iter()
        .filter(|m| e.mentions_proposees.contains(&m.id))
        .map(|m| m.libelle.clone())
        .collect();
    let noms_mentions: Vec<String> = examen
        .as_ref()
        .map(|x| {
            f.mentions
                .iter()
                .filter(|m| x.mention_type_ids.contains(&m.id))
                .map(|m| m.libelle.clone())
                .collect()
        })
        .unwrap_or_default();
    let resume = format!(
        "Moyenne générale : {} · {} demi-journée(s) d'absence dont {} non justifiée(s) · {} retard(s)",
        moyenne(e.moyenne_generale),
        e.absences,
        e.absences_non_justifiees,
        e.retards
    );
    view! {
        <li class="jvs-ligne jvs-ligne--bloc eva-eleve">
            <div class="eva-eleve__tete">
                <strong>{e.nom.clone()}</strong>
                <span class="texte-attenue eva-prive">{resume}</span>
                {marque.map(|m| view! {
                    <Badge libelle=format!("À discuter : {}", m.motifs.iter().map(|x| libelle(&MOTIFS, x)).collect::<Vec<_>>().join(", ")) ton=TonEtat::Avertissement/>
                })}
                {(!avis.is_empty()).then(|| view! { <Badge libelle=format!("{} avis", avis.len()) ton=TonEtat::Info/> })}
                {examine.then(|| view! { <Badge libelle="Examiné" ton=TonEtat::Ok/> })}
            </div>
            {examen.as_ref().and_then(|x| x.appreciation_conseil.clone()).map(|a| view! { <p class="eva-citation">{format!("Conseil : {a}")}</p> })}
            {(!noms_mentions.is_empty()).then(|| view! { <p>{format!("Mentions : {}", noms_mentions.join(", "))}</p> })}
            {examen.as_ref().and_then(|x| x.proposition_nature.clone()).map(|p| view! {
                <p class="texte-attenue">{format!("Proposition du conseil : {}", libelle(&PROPOSITIONS, &p))}</p>
            })}
            {(!proposees.is_empty() && !examine).then(|| view! {
                <p class="texte-attenue">{format!("Proposé par vos règles : {}", proposees.join(", "))}</p>
            })}
            {f.peut_preparer.then(|| view! { <Dossier conseil=id eleve=eleve_id nom=e.nom.clone()/> })}
            {(preparation || examinable || !avis.is_empty()).then(|| view! {
                <details class="eva-details">
                    <summary>{if examinable { format!("Examiner {}", e.nom) } else { format!("Avis sur {}", e.nom) }}</summary>
                    <ul class="jvs-liste">
                        {avis.iter().map(|a| view! {
                            <li class="jvs-ligne jvs-ligne--bloc">
                                <strong>{nom_auteur(a.auteur_user_id)}</strong>
                                {(a.nature == "note_president").then(|| view! { <Badge libelle="Note au président" ton=TonEtat::Avertissement/> })}
                                <span>{a.texte.clone()}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                    {preparation.then(|| view! { <Contribution conseil=id eleve=eleve_id miens=miens.clone() prefixe=prefixe.clone() ecriture=ecriture/> })}
                    {examinable.then(|| view! { <Examen delegue_concerne=e.delegue_concerne conseil=id eleve=eleve_id examen=examen.clone() mentions=f.mentions.clone() prefixe=prefixe.clone() ecriture=ecriture/> })}
                </details>
            })}
        </li>
    }
}

/// BUL-120 : le dossier d'un élève, chargé seulement quand on l'ouvre.
#[component]
fn Dossier(conseil: Uuid, eleve: Uuid, nom: String) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let donnees = LocalResource::new(move || async move {
        if ouvert.get() {
            Some(session::client().conseil_dossier(conseil, eleve).await)
        } else {
            None
        }
    });
    view! {
        <details class="eva-details" on:toggle=move |_| ouvert.set(true)>
            <summary>{format!("Dossier de {nom}")}</summary>
            {move || match donnees.get().flatten() {
                None => view! { <Squelette libelle="Chargement du dossier"/> }.into_any(),
                Some(Err(e)) => view! { <p class="ui-erreur">{e.to_string()}</p> }.into_any(),
                Some(Ok(d)) => view! { <ContenuDossier d=d/> }.into_any(),
            }}
        </details>
    }
}

#[component]
fn ContenuDossier(d: DossierEleveDto) -> impl IntoView {
    let chiffre = |v: Option<f64>| moyenne(v);
    view! {
        {(!d.alertes.is_empty()).then(|| view! {
            <p>{d.alertes.iter().map(|a| view! { <Badge libelle=a.clone() ton=TonEtat::Avertissement/> }).collect_view()}</p>
        })}
        <p>{format!("Moyenne générale : {} (période précédente : {}).", chiffre(d.moyenne_generale), chiffre(d.moyenne_precedente))}</p>
        {(d.sans_appreciation > 0).then(|| view! {
            <p class="texte-attenue">{format!("{} appréciation(s) pas encore validée(s).", d.sans_appreciation)}</p>
        })}
        <ul class="jvs-liste">
            {d.matieres.iter().map(|m| view! {
                <li class="jvs-ligne jvs-ligne--bloc">
                    <strong>{m.matiere.clone()}</strong>
                    <span class="texte-attenue">{format!("{} (avant : {}) · classe {}, de {} à {}", chiffre(m.moyenne), chiffre(m.precedente), chiffre(m.classe), chiffre(m.min), chiffre(m.max))}</span>
                    {m.synthese.clone().map(|s| view! { <span>{format!("Compétences : {s}")}</span> })}
                    {m.appreciation.clone().map(|a| view! { <span class="eva-citation">{a}</span> })}
                </li>
            }).collect_view()}
        </ul>
        {(!d.voeux.is_empty()).then(|| view! {
            <p><strong>"Vœux de l'élève : "</strong>{d.voeux.join(", ")}</p>
        })}
        {(!d.mentions_passees.is_empty()).then(|| view! {
            <p><strong>"Conseils précédents"</strong></p>
            <ul class="jvs-liste">
                {d.mentions_passees.iter().map(|p| view! {
                    <li class="jvs-ligne jvs-ligne--bloc">
                        <strong>{p.periode.clone()}</strong>
                        <span>{if p.mentions.is_empty() { "Aucune mention".to_string() } else { p.mentions.join(", ") }}</span>
                        {p.appreciation.clone().map(|a| view! { <span class="eva-citation">{a}</span> })}
                    </li>
                }).collect_view()}
            </ul>
        })}
    }
}

/// Avis et signalement « à discuter » pendant la préparation.
#[component]
fn Contribution(
    conseil: Uuid,
    eleve: Uuid,
    miens: Vec<AvisDto>,
    prefixe: String,
    ecriture: Ecriture,
) -> impl IntoView {
    // Un avis déjà déposé est repris dans la zone : l'enregistrer de nouveau le remplace.
    let deja = |nature: &str| {
        miens
            .iter()
            .find(|a| a.nature == nature)
            .map(|a| a.texte.clone())
    };
    let (mon_avis, ma_note) = (deja("avis"), deja("note_president"));
    let au_president = RwSignal::new(mon_avis.is_none() && ma_note.is_some());
    let texte = RwSignal::new(mon_avis.clone().or(ma_note.clone()).unwrap_or_default());
    let retraits: Vec<(&'static str, &'static str)> = [
        ("avis", "Retirer mon avis", mon_avis.is_some()),
        (
            "note_president",
            "Retirer ma note au président",
            ma_note.is_some(),
        ),
    ]
    .into_iter()
    .filter(|r| r.2)
    .map(|r| (r.0, r.1))
    .collect();
    let motif = RwSignal::new("difficultes".to_string());
    let deposer = Callback::new(move |_| {
        let body = AvisSaisieDto {
            eleve_id: eleve,
            nature: if au_president.get_untracked() {
                "note_president"
            } else {
                "avis"
            }
            .into(),
            texte: texte.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .conseil_deposer_avis(conseil, &body)
                .await?;
            Ok("Avis enregistré.".into())
        });
    });
    let marquer = Callback::new(move |_| {
        let body = MarquageSaisieDto {
            eleve_id: eleve,
            motif_code: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().conseil_marquer(conseil, &body).await?;
            Ok("Élève signalé à discuter.".into())
        });
    });
    let demarquer = Callback::new(move |_| {
        let body = MarquageSaisieDto {
            eleve_id: eleve,
            motif_code: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().conseil_demarquer(conseil, &body).await?;
            Ok("Signalement retiré.".into())
        });
    });
    let motifs: Vec<(String, String)> = MOTIFS
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    view! {
        <div class="eva-formulaire">
            <ZoneTexte id=format!("av-{prefixe}") libelle="Mon avis (600 caractères)" valeur=texte/>
            <Case id=format!("np-{prefixe}") libelle="Réservé au président" coche=au_president/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=deposer>"Enregistrer mon avis"</Bouton>
            {retraits.into_iter().map(|(nature, libelle)| {
                let retirer = Callback::new(move |_| ecriture.lancer(async move {
                    session::client().conseil_retirer_avis(conseil, eleve, nature).await?;
                    Ok("Avis retiré.".into())
                }));
                view! { <Bouton variante=Variante::Discret on_click=retirer>{libelle}</Bouton> }
            }).collect_view()}
            <Selection id=format!("mt-{prefixe}") libelle="À discuter pour" valeur=motif options=motifs/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=marquer>"Signaler"</Bouton>
            <Bouton variante=Variante::Discret on_click=demarquer>"Retirer mon signalement"</Bouton>
        </div>
    }
}

/// Examen d'un élève en séance.
#[component]
fn Examen(
    delegue_concerne: bool,
    conseil: Uuid,
    eleve: Uuid,
    examen: Option<ExamenDto>,
    mentions: Vec<MentionTypeDto>,
    prefixe: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let x = examen.clone();
    let champ = |v: Option<Option<String>>| RwSignal::new(v.flatten().unwrap_or_default());
    let appreciation = champ(x.as_ref().map(|x| x.appreciation_conseil.clone()));
    let avis = champ(x.as_ref().map(|x| x.avis_examen.clone()));
    let proposition = champ(x.as_ref().map(|x| x.proposition_nature.clone()));
    let motif = champ(x.as_ref().map(|x| x.proposition_motif.clone()));
    let pourquoi = RwSignal::new(String::new());
    let deja = x.as_ref().is_some_and(|x| x.etat == "arrete");
    // BUL-463 : proposé pour un délégué ou l'enfant d'un délégué ; le président peut le décocher.
    let sortis = RwSignal::new(x.as_ref().map_or(delegue_concerne, |x| x.delegues_sortis));
    let cases: Vec<(Uuid, String, RwSignal<bool>)> = mentions
        .iter()
        .map(|m| {
            let coche = x
                .as_ref()
                .is_some_and(|x| x.mention_type_ids.contains(&m.id));
            (m.id, m.libelle.clone(), RwSignal::new(coche))
        })
        .collect();
    let lues = cases.clone();
    let vide =
        |s: RwSignal<String>| Some(s.get_untracked().trim().to_string()).filter(|s| !s.is_empty());
    let arreter = Callback::new(move |_| {
        let body = ArretExamenDto {
            eleve_id: eleve,
            appreciation_conseil: vide(appreciation),
            avis_examen: vide(avis),
            proposition_nature: vide(proposition),
            proposition_motif: vide(motif),
            mention_type_ids: lues
                .iter()
                .filter(|c| c.2.get_untracked())
                .map(|c| c.0)
                .collect(),
            motif_modification: vide(pourquoi),
        };
        ecriture.lancer(async move {
            session::client().conseil_arreter(conseil, &body).await?;
            Ok("Examen enregistré.".into())
        });
    });
    let noter_sortie = Callback::new(move |_| {
        let body = DeleguesSortisDto {
            eleve_id: eleve,
            sortis: sortis.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .conseil_delegues_sortis(conseil, &body)
                .await?;
            Ok("Sortie des délégués notée.".into())
        });
    });
    let opts = |t: &[(&str, &str)]| -> Vec<(String, String)> {
        t.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    view! {
        <div class="eva-formulaire">
            <ZoneTexte id=format!("ex-ap-{prefixe}") libelle="Appréciation du conseil" valeur=appreciation/>
            <fieldset>
                <legend>"Mentions"</legend>
                {cases.into_iter().map(|(m, l, c)| view! { <Case id=format!("ex-m-{prefixe}-{m}") libelle=l coche=c/> }).collect_view()}
            </fieldset>
            <Selection id=format!("ex-av-{prefixe}") libelle="Avis pour l'examen" valeur=avis options=opts(&AVIS_EXAMEN)/>
            <Selection id=format!("ex-pr-{prefixe}") libelle="Proposition du conseil" valeur=proposition options=opts(&PROPOSITIONS)/>
            <ChampTexte id=format!("ex-mo-{prefixe}") libelle="Motif de la proposition" valeur=motif/>
            {deja.then(|| view! { <ChampTexte id=format!("ex-pq-{prefixe}") libelle="Motif de la modification" valeur=pourquoi/> })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=arreter>
                {if deja { "Modifier l'examen" } else { "Arrêter l'examen" }}
            </Bouton>
            <Case id=format!("ex-dl-{prefixe}") libelle="Les délégués sont sortis pour cet élève" coche=sortis/>
            <Bouton variante=Variante::Discret on_click=noter_sortie>"Noter la sortie"</Bouton>
        </div>
    }
}

/// Procès-verbal et synthèse pour les délégués, une fois le conseil tenu.
#[component]
fn Proces(d: Donnees, pv: PvApercuDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.fiche.conseil.id;
    let preside = d.fiche.preside;
    let p = pv.pv.clone();
    let valide = p.as_ref().is_some_and(|p| p.etat == "valide");
    let version = p.as_ref().map(|p| p.version);
    let synthese = RwSignal::new(
        p.as_ref()
            .and_then(|p| p.texte_synthese.clone())
            .unwrap_or_default(),
    );
    let interventions = RwSignal::new(
        p.as_ref()
            .and_then(|p| p.interventions_delegues.clone())
            .unwrap_or_default(),
    );
    let s = d.synthese.clone();
    let s_valide = s.as_ref().is_some_and(|s| s.valide_le.is_some());
    let s_modifie = s.as_ref().map(|s| s.modifie_le);
    let delegues = RwSignal::new(s.as_ref().map(|s| s.texte.clone()).unwrap_or_default());
    let vide =
        |s: RwSignal<String>| Some(s.get_untracked().trim().to_string()).filter(|s| !s.is_empty());
    let noter = Callback::new(move |_| {
        let body = PvSaisieDto {
            texte_synthese: vide(synthese),
            interventions_delegues: vide(interventions),
        };
        ecriture.lancer(async move {
            session::client().conseil_noter_pv(id, &body).await?;
            Ok("Brouillon du procès-verbal enregistré.".into())
        });
    });
    let valider = Callback::new(move |_| {
        let Some(v) = version else { return };
        ecriture.lancer(async move {
            session::client().conseil_valider_pv(id, v).await?;
            Ok("Procès-verbal validé et figé.".into())
        });
    });
    let noter_s = Callback::new(move |_| {
        let t = delegues.get_untracked();
        ecriture.lancer(async move {
            session::client().conseil_noter_synthese(id, &t).await?;
            Ok("Synthèse enregistrée.".into())
        });
    });
    let valider_s = Callback::new(move |_| {
        let Some(m) = s_modifie else { return };
        ecriture.lancer(async move {
            session::client().conseil_valider_synthese(id, m).await?;
            Ok("Synthèse des délégués validée.".into())
        });
    });
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().conseil_clore(id).await?;
            Ok("Conseil clos.".into())
        });
    });
    let telecharger = Callback::new(move |_| {
        leptos::task::spawn_local(async move {
            let r = match session::client().conseil_pv_pdf(id).await {
                Ok(o) => crate::noyau::telechargement::enregistrer_telechargement(
                    "proces-verbal.pdf",
                    "application/pdf",
                    &o,
                ),
                Err(e) => Err(crate::noyau::ecriture::message_echec(e)),
            };
            ecriture.erreur.set(r.err());
        });
    });
    let a_clore = preside && valide && s_valide && d.fiche.conseil.etat == "tenu";
    view! {
        <h2>"Procès-verbal"</h2>
        <p class="texte-attenue">{format!("{} présent(s), {} excusé(s), {} absent(s), {} élève(s) examiné(s).", pv.presents.len(), pv.excuses.len(), pv.absents.len(), pv.decisions.len())}</p>
        {if valide {
            view! {
                <Badge libelle="Validé" ton=TonEtat::Ok/>
                <p>{synthese.get_untracked()}</p>
                <p>{interventions.get_untracked()}</p>
                <Bouton variante=Variante::Secondaire on_click=telecharger>"Télécharger le procès-verbal (PDF)"</Bouton>
            }.into_any()
        } else {
            view! {
                <div class="eva-formulaire">
                    <ZoneTexte id="pv-syn" libelle="Synthèse de la classe" valeur=synthese/>
                    <ZoneTexte id="pv-int" libelle="Interventions des délégués" valeur=interventions/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=noter>"Enregistrer le brouillon"</Bouton>
                    {(preside && version.is_some()).then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=valider>"Valider le procès-verbal"</Bouton>
                    })}
                </div>
            }.into_any()
        }}
        <h2>"Synthèse pour les délégués des parents"</h2>
        <p class="texte-attenue">"Aucun nom d'élève : le serveur la refuse sinon."</p>
        {if s_valide {
            view! { <Badge libelle="Validée" ton=TonEtat::Ok/> <p>{delegues.get_untracked()}</p> }.into_any()
        } else {
            view! {
                <div class="eva-formulaire">
                    <ZoneTexte id="pv-del" libelle="Texte (2 000 caractères)" valeur=delegues/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=noter_s>"Enregistrer"</Bouton>
                    {(preside && s_modifie.is_some()).then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=valider_s>"Valider la synthèse"</Bouton>
                    })}
                </div>
            }.into_any()
        }}
        {a_clore.then(|| view! {
            <p class="texte-attenue">"Le procès-verbal et la synthèse sont validés. Clore le conseil le fige définitivement."</p>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=clore>"Clore le conseil"</Bouton>
        })}
    }
}
