//! Missions du personnel (socle 6, lot P11e, PRS-60 à PRS-65) : `/web/personnels/missions`. Chaque membre du
//! personnel voit ses propres missions et celles de l'établissement ; terminer ou annuler une mission exige
//! `missions.gerer`. Le serveur reste l'autorité (éligibilité, rôle appliqué au périmètre, historique).

pub mod modele;
mod suite;

use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_missions::{MissionDto, TableauPpDto, TypeMissionDto};
use ent_types::referentiel_admin::NiveauDto;
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{gestes_de_passage, 
    candidats_pp, corps_nomination, libelle_avertissement, libelle_statut, nominations_pp,
    options_natures, periode, peut_annuler, peut_terminer, phrase_annuler, phrase_sans_pp,
    phrase_simulation, phrase_terminer, pp_en_cours, resume_perimetre, statut, ton_statut,
    types_nommables,
};
use suite::{ExpliquerAcces, OptionsAgents, PasserLaMain, Reconduction};

#[component]
pub fn PageMissions() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Missions du personnel"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Missions du personnel".to_string()
            sous_titre="Professeurs principaux, référents, coordinateurs, tuteurs…".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Missions/> }.into_any(),
        }}
    }
}

#[component]
fn Missions() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let historique = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let mes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().mes_missions_personnel().await }
    });
    let toutes = LocalResource::new(move || {
        let _ = version.get();
        let h = historique.get();
        async move { session::client().missions_personnel(h).await }
    });
    // Une seule lecture de l'annuaire pour tous les « à qui ? » de la page.
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let agents: OptionsAgents = StoredValue::new(vec![(String::new(), "Choisir".to_string())]);
    let annuaire_lu = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(r) = annuaire.get() {
            agents.update_value(|v| {
                v.truncate(1);
                v.extend(
                    r.unwrap_or_default()
                        .into_iter()
                        .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
                );
            });
            annuaire_lu.set(true);
        }
    });
    let a_terminer = RwSignal::new(None::<MissionDto>);
    let a_annuler = RwSignal::new(None::<MissionDto>);
    let ouvert_terminer = RwSignal::new(false);
    let ouvert_annuler = RwSignal::new(false);
    let demander_terminer = Callback::new(move |m: MissionDto| {
        a_terminer.set(Some(m));
        ouvert_terminer.set(true);
    });
    let demander_annuler = Callback::new(move |m: MissionDto| {
        a_annuler.set(Some(m));
        ouvert_annuler.set(true);
    });
    let terminer = Callback::new(move |_| {
        if let Some(m) = a_terminer.get_untracked() {
            let id = m.id;
            ecriture.lancer(async move {
                session::client().terminer_mission(id, aujourdhui()).await?;
                Ok("Mission terminée.".to_string())
            });
        }
    });
    let annuler = Callback::new(move |_| {
        if let Some(m) = a_annuler.get_untracked() {
            let id = m.id;
            ecriture.lancer(async move {
                session::client().annuler_mission(id).await?;
                Ok("Mission annulée.".to_string())
            });
        }
    });
    let msg_terminer = Signal::derive(move || {
        a_terminer
            .get()
            .map(|m| phrase_terminer(&m))
            .unwrap_or_default()
    });
    let msg_annuler = Signal::derive(move || {
        a_annuler
            .get()
            .map(|m| phrase_annuler(&m))
            .unwrap_or_default()
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_gerer_missions().then(|| view! { <Nomination ecriture=ecriture/> <ProfesseursPrincipaux ecriture=ecriture version=version/> })}
        <section class="mis-section" aria-labelledby="mis-mes">
            <h2 id="mis-mes" class="vs-section-titre">"Mes missions"</h2>
            {move || match mes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de vos missions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucune mission" message="Aucune mission ne vous est confiée pour le moment."/> }.into_any()
                }
                Some(Ok(_)) if !annuaire_lu.get() => view! { <Squelette lignes=2 libelle="Chargement de vos missions…"/> }.into_any(),
                Some(Ok(l)) => view! { <ListeMissions missions=l gerer=false miennes=true agents=agents ecriture=ecriture terminer=demander_terminer annuler=demander_annuler/> }.into_any(),
            }}
        </section>
        <section class="mis-section" aria-labelledby="mis-etab">
            <h2 id="mis-etab" class="vs-section-titre">"Missions de l'établissement"</h2>
            <Case id="mis-historique" libelle="Afficher aussi les missions terminées et annulées" coche=historique/>
            {move || match toutes.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des missions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| toutes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucune mission" message="Aucune mission ne correspond."/> }.into_any()
                }
                Some(Ok(_)) if !annuaire_lu.get() => view! { <Squelette lignes=4 libelle="Chargement des missions…"/> }.into_any(),
                Some(Ok(l)) => {
                    let gerer = moteur.get().peut_gerer_missions();
                    view! { <ListeMissions missions=l gerer=gerer miennes=false agents=agents ecriture=ecriture terminer=demander_terminer annuler=demander_annuler/> }.into_any()
                }
            }}
        </section>
        {move || (moteur.get().peut_gerer_missions() && annuaire_lu.get()).then(|| view! {
            <section class="mis-section" aria-labelledby="mis-outils">
                <h2 id="mis-outils" class="vs-section-titre">"Outils"</h2>
                <Reconduction ecriture=ecriture/>
                <ExpliquerAcces agents=agents ecriture=ecriture/>
            </section>
        })}
        <ConfirmationDetaillee
            ouvert=ouvert_terminer
            id="mis-terminer"
            titre="Terminer la mission"
            message=msg_terminer
            libelle_confirmer="Terminer la mission"
            danger=true
            on_confirmer=terminer
        />
        <ConfirmationDetaillee
            ouvert=ouvert_annuler
            id="mis-annuler"
            titre="Annuler la mission"
            message=msg_annuler
            libelle_confirmer="Annuler la mission"
            danger=true
            on_confirmer=annuler
        />
    }
}

#[component]
fn ListeMissions(
    missions: Vec<MissionDto>,
    gerer: bool,
    miennes: bool,
    agents: OptionsAgents,
    ecriture: Ecriture,
    terminer: Callback<MissionDto>,
    annuler: Callback<MissionDto>,
) -> impl IntoView {
    let jour = aujourdhui();
    let moteur = use_droits_moteur();
    view! {
        <ul class="mis-liste">
            {missions.into_iter().map(|m| {
                let s = statut(&m, jour);
                let m_terminer = m.clone();
                let m_annuler = m.clone();
                let (terminable, a_passer) = (peut_terminer(&m), m.clone());
                let proposer_terminer = gerer && peut_terminer(&m);
                let proposer_annuler = gerer && peut_annuler(&m);
                view! {
                    <li class="mis-ligne">
                        <div class="mis-ligne__tete">
                            <strong>{m.type_libelle.clone()}</strong>
                            <span>{m.agent.clone()}</span>
                            <Badge libelle=libelle_statut(s) ton=ton_statut(s)/>
                            {(!m.droits_appliques).then(|| view! { <Badge libelle="Sans droits appliqués" ton=TonEtat::Neutre/> })}
                        </div>
                        <p class="texte-attenue">{format!("{} — {}", resume_perimetre(&m.perimetres), periode(m.du, m.au))}</p>
                        {(!m.avertissements.is_empty()).then(|| view! {
                            <Alerte niveau=Niveau::Avertissement titre="Éligibilité à vérifier">
                                <ul class="mis-avertissements">
                                    {m.avertissements.iter().map(|a| view! { <li>{libelle_avertissement(a)}</li> }).collect_view()}
                                </ul>
                            </Alerte>
                        })}
                        {(proposer_terminer || proposer_annuler).then(|| view! {
                            <div class="mis-actions">
                                {proposer_terminer.then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| terminer.run(m_terminer.clone()))>"Terminer"</Bouton>
                                })}
                                {proposer_annuler.then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annuler.run(m_annuler.clone()))>"Annuler"</Bouton>
                                })}
                            </div>
                        })}
                        {move || {
                            let m = a_passer.clone();
                            gestes_de_passage(miennes, gerer, moteur.get().a("delegations.gerer"), terminable)
                                .into_iter()
                                .map(move |definitif| view! { <PasserLaMain mission=m.clone() definitif=definitif agents=agents ecriture=ecriture/> })
                                .collect_view()
                        }}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

type Referentiels = (
    Vec<TypeMissionDto>,
    Vec<AgentResumeDto>,
    Vec<ClasseApi>,
    Vec<NiveauDto>,
);

#[component]
fn Nomination(ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<Referentiels, ApiError>((
            c.types_mission().await?,
            c.annuaire_personnel("", "actif").await?,
            c.classes(aujourdhui()).await?,
            c.niveaux().await?,
        ))
    });
    view! {
        <section class="mis-section" aria-labelledby="mis-nommer">
            <h2 id="mis-nommer" class="vs-section-titre">"Nommer"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du formulaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <FormulaireNomination donnees=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireNomination(donnees: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let (types, agents, classes, niveaux) = donnees;
    let type_id = RwSignal::new(String::new());
    let agent_id = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let cible = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options_types: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            types_nommables(&types)
                .into_iter()
                .map(|t| (t.id.to_string(), t.libelle.clone())),
        )
        .collect();
    let options_agents: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            agents
                .iter()
                .map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())),
        )
        .collect();
    let vide = || (String::new(), "—".to_string());
    let options_classes: Vec<(String, String)> = std::iter::once(vide())
        .chain(
            classes
                .iter()
                .map(|c| (c.id.to_string(), c.libelle.clone())),
        )
        .collect();
    let options_niveaux: Vec<(String, String)> = std::iter::once(vide())
        .chain(
            niveaux
                .iter()
                .map(|n| (n.id.to_string(), n.libelle.clone())),
        )
        .collect();
    Effect::new(move |_| {
        nature.track();
        cible.set(String::new());
    });
    let types_pour_natures = types.clone();
    let natures = move || {
        let choisi = type_id.get();
        let opts = types_pour_natures
            .iter()
            .find(|t| t.id.to_string() == choisi)
            .map(options_natures)
            .unwrap_or_default();
        if !opts.iter().any(|(n, _)| *n == nature.get_untracked()) {
            nature.set(opts.first().map(|(n, _)| n.clone()).unwrap_or_default());
        }
        opts
    };
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match corps_nomination(
            &type_id.get_untracked(),
            &agent_id.get_untracked(),
            &nature.get_untracked(),
            &cible.get_untracked(),
        ) {
            Err(raison) => erreur.set(Some(raison.to_string())),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let m = session::client().nommer_mission(&corps).await?;
                    Ok(format!("{} nommé(e) : {}.", m.agent, m.type_libelle))
                });
            }
        }
    };
    let apercu = RwSignal::new(None::<String>);
    let simuler = Callback::new(move |_| {
        match corps_nomination(
            &type_id.get_untracked(),
            &agent_id.get_untracked(),
            &nature.get_untracked(),
            &cible.get_untracked(),
        ) {
            Err(raison) => erreur.set(Some(raison.to_string())),
            Ok(corps) => {
                erreur.set(None);
                // Lecture seule : pas d'écriture annoncée, la page ne se recharge pas.
                leptos::task::spawn_local(async move {
                    match session::client().simuler_mission(&corps).await {
                        Ok(s) => apercu.set(Some(phrase_simulation(&s))),
                        Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                    }
                });
            }
        }
    });
    view! {
        <form class="mis-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="mis-type" libelle="Type de mission" valeur=type_id options=options_types requis=true/>
            <Selection id="mis-agent" libelle="Personne à nommer" valeur=agent_id options=options_agents requis=true/>
            {move || {
                let opts = natures();
                view! { <Selection id="mis-nature" libelle="Périmètre" valeur=nature options=opts requis=true/> }
            }}
            {move || match nature.get().as_str() {
                "classe" => view! { <Selection id="mis-cible-classe" libelle="Classe" valeur=cible options=options_classes.clone() requis=true/> }.into_any(),
                "niveau" => view! { <Selection id="mis-cible-niveau" libelle="Niveau" valeur=cible options=options_niveaux.clone() requis=true/> }.into_any(),
                "discipline" => view! { <Discipline cible=cible/> }.into_any(),
                _ => ().into_any(),
            }}
            {move || erreur.get().map(|m| view! { <p class="mis-erreur" role="alert">{m}</p> })}
            {move || apercu.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
            <p class="texte-attenue">"Les dates, l'éligibilité et les droits appliqués sont décidés par le serveur."</p>
            <div class="mis-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Nommer"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=simuler>"Voir ce que cela ouvre"</Bouton>
            </div>
        </form>
    }
}

/// Discipline à coordonner : une matière de l'établissement, sous le code que le serveur sait retrouver.
#[component]
fn Discipline(cible: RwSignal<String>) -> impl IntoView {
    let matieres =
        LocalResource::new(|| async { session::client().matieres_structure(false).await });
    view! {
        {move || match matieres.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des matières…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| matieres.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let options = std::iter::once((String::new(), "—".to_string()))
                    .chain(l.into_iter().map(|m| (ent_types::personnels_missions::code_discipline(&m.libelle), m.libelle)))
                    .collect::<Vec<_>>();
                view! { <Selection id="mis-cible-discipline" libelle="Discipline" valeur=cible options=options requis=true/> }.into_any()
            }
        }}
    }
}

#[component]
fn ProfesseursPrincipaux(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let tableau = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().tableau_pp().await }
    });
    view! {
        <section class="mis-section" aria-labelledby="mis-pp">
            <h2 id="mis-pp" class="vs-section-titre">"Professeurs principaux"</h2>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) if t.classes.is_empty() => {
                    view! { <EtatVide titre="Aucune classe" message="Aucune classe pour l'année en cours."/> }.into_any()
                }
                Some(Ok(t)) => view! { <TableauPp tableau=t ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauPp(tableau: TableauPpDto, ecriture: Ecriture) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let sans = phrase_sans_pp(tableau.classes_sans_pp.len());
    let lignes: Vec<_> = tableau
        .classes
        .iter()
        .map(|c| {
            let choix = RwSignal::new(String::new());
            let options: Vec<(String, String)> =
                std::iter::once((String::new(), "Ne pas changer".to_string()))
                    .chain(
                        candidats_pp(c)
                            .into_iter()
                            .map(|a| (a.agent_id.to_string(), a.agent.clone())),
                    )
                    .collect();
            (
                c.classe_id,
                c.classe.clone(),
                pp_en_cours(c),
                choix,
                options,
            )
        })
        .collect();
    let signaux: Vec<(uuid::Uuid, RwSignal<String>)> =
        lignes.iter().map(|(id, _, _, c, _)| (*id, *c)).collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let choix: Vec<_> = signaux
            .iter()
            .map(|(id, s)| (*id, s.get_untracked()))
            .collect();
        match nominations_pp(&choix) {
            Err(raison) => erreur.set(Some(raison.to_string())),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let l = session::client().nommer_pp_lot(&corps).await?;
                    Ok(format!(
                        "{} nomination(s) enregistrée(s).",
                        l.missions.len()
                    ))
                });
            }
        }
    };
    view! {
        <p class="texte-attenue">{sans}</p>
        <form class="mis-formulaire mis-formulaire--large" on:submit=soumettre novalidate=true>
            {lignes.into_iter().map(|(id, classe, actuels, choix, options)| view! {
                <div class="mis-pp-ligne">
                    <strong>{classe}</strong>
                    <span class="texte-attenue">{format!("Actuellement : {actuels}")}</span>
                    <Selection id=format!("mis-pp-{id}") libelle="Ajouter un professeur principal" valeur=choix options=options/>
                </div>
            }).collect_view()}
            {move || erreur.get().map(|m| view! { <p class="mis-erreur" role="alert">{m}</p> })}
            <div class="mis-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}
