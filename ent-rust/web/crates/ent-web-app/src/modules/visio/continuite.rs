//! Continuité pédagogique (socle 33, lots VI6 et VI7) : le programme du jour des familles, les cours à proposer des
//! enseignants, et pour la direction l'activation (dont la fermeture d'un jour), le suivi des élèves joints et le plan.
//! Les droits sont ceux du serveur : un geste non permis est refusé et le refus affiché.

use ent_web_api::{
    ActivationContinuite, ApercuContinuite, ApiError, EleveContinuite, PlanContinuiteDetail,
    SeanceContinuite,
};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::continuite_modele::{
    en_cours_ou_a_venir, libelle, lire_fin, lire_jour, phrase_classe, phrase_periode, MOTIFS,
    MOYENS, SCENARIOS, SECTIONS,
};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn lignes_seances(l: Vec<SeanceContinuite>) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {l.into_iter().map(|s| view! {
                <li class="jvs-ligne">
                    <span>
                        <strong>{format!("{} {}", s.jour.format("%d/%m"), s.heure_debut.format("%H h %M"))}</strong>
                        {format!(" · {} · {}", s.matiere_libelle, s.classe)}
                    </span>
                    <a href=format!("/web/visio/salle/seance/{}", s.id)>"Ouvrir la salle"</a>
                </li>
            }).collect_view()}
        </ul>
    }
}

#[component]
pub fn PageContinuite() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let personnel = Memo::new(move |_| droits.get().personnel);
    let famille = Memo::new(move |_| droits.get().portail_famille);
    let activer = Memo::new(move |_| moteur.get().a("continuite.activer"));
    let suivre = Memo::new(move |_| moteur.get().a("continuite.suivre"));
    let gerer = Memo::new(move |_| moteur.get().a("continuite.gerer"));
    view! {
        <Title text="Continuité pédagogique"/>
        <EnTetePage
            surtitre="Visio".to_string()
            titre="Continuité pédagogique".to_string()
            sous_titre="Quand l'établissement ou une classe ferme : ce qui est prévu, qui est joint, ce qu'il reste à faire.".to_string()
        />
        {move || famille.get().then(|| view! { <ProgrammeDuJour/> })}
        {move || personnel.get().then(|| view! { <MesSeances/> })}
        {move || (personnel.get() && (activer.get() || suivre.get())).then(|| view! { <Activations peut_activer=activer/> })}
        {move || (personnel.get() && gerer.get()).then(|| view! { <Plan/> })}
        <p><a href="/web/visio">"Retour à « Aujourd'hui en visio »"</a></p>
    }
}

#[component]
fn ProgrammeDuJour() -> impl IntoView {
    let jours = LocalResource::new(|| async { session::client().continuite_aujourdhui().await });
    view! {
        <section class="ra-section" aria-labelledby="cont-jour">
            <h2 id="cont-jour" class="vs-section-titre">"Aujourd'hui"</h2>
            {move || match jours.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| jours.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune continuité en cours : les cours ont lieu comme d'habitude."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|j| {
                    let demi = j.demi_groupe.map(|d| format!(" (demi-groupe {d})")).unwrap_or_default();
                    view! {
                        <Alerte niveau=Niveau::Info titre=format!("{}{demi}", libelle(&SCENARIOS, &j.scenario))/>
                        {if j.seances.is_empty() {
                            view! { <p class="texte-attenue">"Aucun cours à distance programmé aujourd'hui."</p> }.into_any()
                        } else {
                            lignes_seances(j.seances).into_any()
                        }}
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn MesSeances() -> impl IntoView {
    let seances = LocalResource::new(|| async { session::client().continuite_mes_seances().await });
    view! {
        {move || match seances.get() {
            // Sans activation, la liste est vide : la section ne s'affiche pas.
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="ra-section" aria-labelledby="cont-mes">
                    <h2 id="cont-mes" class="vs-section-titre">"Mes cours à proposer à distance"</h2>
                    {lignes_seances(l)}
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Activations(peut_activer: Memo<bool>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().continuite_activations().await }
    });
    view! {
        <section class="ra-section" aria-labelledby="cont-act">
            <h2 id="cont-act" class="vs-section-titre">"En cours et à venir"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let jour = aujourdhui();
                    let actives: Vec<ActivationContinuite> = l.into_iter().filter(|a| en_cours_ou_a_venir(a, jour)).collect();
                    if actives.is_empty() {
                        view! { <EtatVide titre="Aucune continuité en cours" message="Les cours ont lieu comme d'habitude."/> }.into_any()
                    } else {
                        actives.into_iter().map(|a| view! { <Suivi activation=a peut_activer=peut_activer version=version/> }).collect_view().into_any()
                    }
                }
            }}
        </section>
        {move || peut_activer.get().then(|| view! { <Activer version=version/> })}
    }
}

/// Une activation : par classe qui est joint, les élèves sans contact et les élèves à accueillir.
#[component]
fn Suivi(
    activation: ActivationContinuite,
    peut_activer: Memo<bool>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let id = activation.id;
    let titre = format!(
        "{} ({}), {}",
        libelle(&SCENARIOS, &activation.scenario_type),
        libelle(&MOTIFS, &activation.motif_code),
        phrase_periode(&activation)
    );
    let relu = RwSignal::new(0u32);
    let tableau = LocalResource::new(move || {
        relu.get();
        async move {
            let c = session::client();
            Ok::<_, ApiError>((
                c.continuite_tableau(id).await?,
                c.continuite_non_joints(id).await?,
                // La liste d'accueil est réservée à qui active : un accompagnant qui suit seulement ne la voit pas.
                match c.continuite_accueil(id).await {
                    Ok(l) => Some(l),
                    Err(ApiError::Interdit(_)) => None,
                    Err(e) => return Err(e),
                },
            ))
        }
    });
    let moyen = RwSignal::new("telephone".to_string());
    let retour = RwSignal::new(None::<String>);
    let terminer = RwSignal::new(false);
    let contacter = move |eleve: Uuid| {
        retour.set(None);
        let m = moyen.get_untracked();
        spawn_local(async move {
            match session::client().continuite_contact(id, eleve, &m).await {
                Ok(()) => relu.update(|v| *v += 1),
                Err(e) => retour.set(Some(message_echec(e))),
            }
        });
    };
    let desactiver = move |_| {
        spawn_local(async move {
            match session::client().continuite_desactiver(id).await {
                Ok(()) => version.update(|v| *v += 1),
                Err(e) => retour.set(Some(message_echec(e))),
            }
        });
    };
    let prefixe = StoredValue::new(format!("cont-{id}"));
    view! {
        <article class="ra-section">
            <h3>{titre}</h3>
            {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Info titre=message_echec(e)/> }.into_any(),
                Some(Ok((classes, non_joints, accueil))) => view! {
                    <ul class="jvs-liste">
                        {classes.iter().map(|c| view! { <li class="jvs-ligne">{phrase_classe(c)}</li> }).collect_view()}
                    </ul>
                    <Liste titre="Sans contact cette semaine" eleves=non_joints.clone() vide="Tous les élèves ont été joints."/>
                    {(!non_joints.is_empty()).then(|| view! {
                        <details>
                            <summary>"Noter un contact"</summary>
                            <Selection id=format!("{}-moyen", prefixe.get_value()) libelle="Comment l'élève a été joint" valeur=moyen options=options(&MOYENS)/>
                            <ul class="jvs-liste">
                                {non_joints.into_iter().map(|e| {
                                    let eleve = e.eleve_id;
                                    let nom = format!("{} {}", e.prenom, e.nom);
                                    view! {
                                        <li class="jvs-ligne">
                                            <span>{nom.clone()}</span>
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte
                                                libelle_accessible=format!("Noter un contact avec {nom}")
                                                on_click=Callback::new(move |_| contacter(eleve))>
                                                "Joint"
                                            </Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </details>
                    })}
                    {accueil.map(|l| view! { <Liste titre="À accueillir sur place" eleves=l vide="Aucun élève à accueillir."/> })}
                }.into_any(),
            }}
            {move || peut_activer.get().then(|| view! {
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| terminer.set(true))>"Mettre fin"</Bouton>
            })}
            <Confirmation
                ouvert=terminer
                id=format!("{}-fin", prefixe.get_value())
                titre="Mettre fin à cette continuité ?"
                message="Les cours reprennent comme d'habitude. Ce qui a été noté est conservé."
                libelle_confirmer="Mettre fin"
                on_confirmer=Callback::new(desactiver)
            />
        </article>
    }
}

#[component]
fn Liste(titre: &'static str, eleves: Vec<EleveContinuite>, vide: &'static str) -> impl IntoView {
    view! {
        <details>
            <summary>{format!("{titre} ({})", eleves.len())}</summary>
            {if eleves.is_empty() {
                view! { <p class="texte-attenue">{vide}</p> }.into_any()
            } else {
                view! {
                    <ul class="jvs-liste">
                        {eleves.into_iter().map(|e| view! { <li class="jvs-ligne">{format!("{} {}", e.prenom, e.nom)}</li> }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </details>
    }
}

/// Fermer un jour en un geste, ou activer une période : toujours un aperçu chiffré avant de confirmer.
#[component]
fn Activer(version: RwSignal<u32>) -> impl IntoView {
    let scenario = RwSignal::new("distance_totale".to_string());
    let motif = RwSignal::new("intemperies".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<ApercuContinuite>);
    let retour = RwSignal::new(None::<String>);
    let occupe = RwSignal::new(false);
    // La date du jour n'existe que dans le navigateur.
    Effect::new(move |_| {
        let j = aujourdhui().format("%Y-%m-%d").to_string();
        debut.set(j.clone());
        fin.set(j);
    });
    // Tout changement de choix invalide l'aperçu.
    Effect::new(move |_| {
        scenario.track();
        motif.track();
        debut.track();
        fin.track();
        apercu.set(None);
    });
    let lire = move || {
        let d = lire_jour(&debut.get_untracked()).ok_or("Date de début illisible.")?;
        let f = lire_fin(&fin.get_untracked(), d)?;
        Ok::<_, &'static str>((d, f))
    };
    let voir = move |_| {
        retour.set(None);
        let (d, f) = match lire() {
            Ok(x) => x,
            Err(m) => return retour.set(Some(m.to_string())),
        };
        let (s, m) = (scenario.get_untracked(), motif.get_untracked());
        occupe.set(true);
        spawn_local(async move {
            let r = session::client().continuite_apercu(&s, &m, d, f).await;
            let _ = occupe.try_set(false);
            match r {
                Ok(a) => {
                    let _ = apercu.try_set(Some(a));
                }
                Err(e) => {
                    let _ = retour.try_set(Some(message_echec(e)));
                }
            }
        });
    };
    let confirmer = move |_| {
        retour.set(None);
        let (d, f) = match lire() {
            Ok(x) => x,
            Err(m) => return retour.set(Some(m.to_string())),
        };
        let (s, m) = (scenario.get_untracked(), motif.get_untracked());
        occupe.set(true);
        spawn_local(async move {
            let r = session::client().continuite_activer(&s, &m, d, f).await;
            let _ = occupe.try_set(false);
            match r {
                Ok(_) => {
                    let _ = apercu.try_set(None);
                    version.update(|v| *v += 1);
                }
                Err(e) => {
                    let _ = retour.try_set(Some(message_echec(e)));
                }
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="cont-activer">
            <h2 id="cont-activer" class="vs-section-titre">"Activer"</h2>
            <p class="texte-attenue">"Pour tout l'établissement. Pour fermer un seul jour, laissez le même jour au début et à la fin."</p>
            <Selection id="cont-scenario" libelle="Organisation" valeur=scenario options=options(&SCENARIOS)/>
            <Selection id="cont-motif" libelle="Motif" valeur=motif options=options(&MOTIFS)/>
            <ChampTexte id="cont-debut" libelle="Premier jour" valeur=debut genre="date"/>
            <ChampTexte id="cont-fin" libelle="Dernier jour (vide : sans date de fin)" valeur=fin genre="date"/>
            {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(voir)>"Voir ce que cela touche"</Bouton>
            {move || apercu.get().map(|a| view! {
                <Alerte
                    niveau=if a.plan_valide { Niveau::Info } else { Niveau::Avertissement }
                    titre=format!("{} élèves de {} classes, {} cours à proposer", a.eleves, a.classes, a.seances_proposees)
                >
                    {(!a.plan_valide).then(|| view! { <p>"Aucun plan de continuité validé : l'activation reste possible."</p> })}
                    <Bouton variante=Variante::Danger en_cours=occupe on_click=Callback::new(confirmer)>"Activer maintenant"</Bouton>
                </Alerte>
            })}
        </section>
    }
}

/// Le plan de l'année : ses parties, sa validation par le chef d'établissement, sa publication.
#[component]
fn Plan() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let plan = LocalResource::new(move || {
        version.get();
        async { session::client().continuite_plan().await }
    });
    let retour = RwSignal::new(None::<String>);
    let preparer = move |_| {
        retour.set(None);
        spawn_local(async move {
            match session::client().continuite_preparer().await {
                Ok(_) => version.update(|v| *v += 1),
                Err(e) => retour.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="cont-plan">
            <h2 id="cont-plan" class="vs-section-titre">"Plan de l'année"</h2>
            {move || retour.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match plan.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du plan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                Some(Ok(None)) => view! {
                    <EtatVide titre="Pas encore de plan cette année" message="Le brouillon reprend celui de l'an dernier s'il existe."/>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(preparer)>"Préparer le plan"</Bouton>
                }.into_any(),
                Some(Ok(Some(d))) => view! { <PlanOuvert detail=d version=version/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn PlanOuvert(detail: PlanContinuiteDetail, version: RwSignal<u32>) -> impl IntoView {
    let id = detail.plan.id;
    let brouillon = detail.plan.etat == "brouillon";
    let retour = RwSignal::new(None::<(Niveau, String)>);
    let resume = RwSignal::new(detail.plan.resume_familles.clone().unwrap_or_default());
    let dire = move |r: Result<(), ApiError>, ok: &'static str, relire: bool| match r {
        Ok(()) => {
            let _ = retour.try_set(Some((Niveau::Succes, ok.to_string())));
            if relire {
                version.update(|v| *v += 1);
            }
        }
        Err(e) => {
            let _ = retour.try_set(Some((Niveau::Erreur, message_echec(e))));
        }
    };
    let valider = move |_| {
        spawn_local(async move {
            dire(
                session::client().continuite_valider(id).await,
                "Plan validé.",
                true,
            );
        });
    };
    let publier = move |_| {
        let r = resume.get_untracked().trim().to_string();
        spawn_local(async move {
            let r = (!r.is_empty()).then_some(r);
            dire(
                session::client().continuite_publier(id, r.as_deref()).await,
                "Plan publié aux personnels.",
                true,
            );
        });
    };
    let etat = match (brouillon, detail.plan.publie_personnels_le.is_some()) {
        (true, _) => "Brouillon",
        (false, false) => "Validé, pas encore publié",
        (false, true) => "Validé et publié",
    };
    view! {
        <p>{format!("Version {} : {etat}.", detail.plan.version)}</p>
        {move || retour.get().map(|(n, m)| view! { <Alerte niveau=n titre=m/> })}
        {SECTIONS.iter().map(|(code, titre)| {
            let code = *code;
            let texte = detail.sections.iter().find(|s| s.code == code).map(|s| s.texte.clone()).unwrap_or_default();
            let valeur = RwSignal::new(texte.clone());
            if brouillon {
                view! {
                    <details>
                        <summary>{*titre}</summary>
                        <ZoneTexte id=format!("cont-s-{code}") libelle=*titre valeur=valeur/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                            let t = valeur.get_untracked();
                            spawn_local(async move {
                                dire(session::client().continuite_section(id, code, &t).await, "Partie enregistrée.", false);
                            });
                        })>"Enregistrer"</Bouton>
                    </details>
                }.into_any()
            } else if texte.is_empty() {
                ().into_any()
            } else {
                view! { <details><summary>{*titre}</summary><p>{texte}</p></details> }.into_any()
            }
        }).collect_view()}
        {brouillon.then(|| view! {
            <Bouton variante=Variante::Primaire on_click=Callback::new(valider)>"Valider le plan (chef d'établissement)"</Bouton>
        })}
        {(!brouillon).then(|| view! {
            <ZoneTexte id="cont-resume" libelle="Résumé pour les familles (facultatif)" valeur=resume/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(publier)>"Publier"</Bouton>
        })}
    }
}
