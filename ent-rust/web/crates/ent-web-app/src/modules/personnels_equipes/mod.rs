//! Équipes du personnel (socle 6, lot P11e, PRS-71 à PRS-75) : `/web/personnels/equipes`. Conseil pédagogique,
//! cellule de veille… Aucune équipe n'ouvre de droits. Lecture selon `personnels.services.lire`, écriture avec
//! `equipes.gerer` ; le serveur reste l'autorité (une équipe confidentielle n'est visible que de ses membres).

pub mod modele;

use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_equipes::{EquipeDto, TypeEquipeDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    agents_ajoutables, caracteristiques, choix_agent, corps_creation, est_modifiable, libelle_etat,
    libelle_role, nom_membre, options_roles, peut_terminer_membre, phrase_clore,
    phrase_terminer_membre, ton_etat,
};

#[component]
pub fn PageEquipes() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Équipes du personnel"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Équipes".to_string()
            sous_titre="Conseil pédagogique, cellule de veille, équipes de projet : qui en fait partie, et jusqu'à quand.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Equipes/> }.into_any(),
        }}
    }
}

type Referentiels = (Vec<TypeEquipeDto>, Vec<AgentResumeDto>);

#[component]
fn Equipes() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let avec_closes = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let equipes = LocalResource::new(move || {
        let _ = version.get();
        let c = avec_closes.get();
        async move { session::client().equipes_personnel(c).await }
    });
    let refs = LocalResource::new(|| async {
        let c = session::client();
        Ok::<Referentiels, ApiError>((
            c.types_equipe().await?,
            c.annuaire_personnel("", "actif").await?,
        ))
    });
    let a_clore = RwSignal::new(None::<EquipeDto>);
    let ouvert_clore = RwSignal::new(false);
    let a_retirer = RwSignal::new(None::<(EquipeDto, uuid::Uuid)>);
    let ouvert_retirer = RwSignal::new(false);
    let demander_clore = Callback::new(move |e: EquipeDto| {
        a_clore.set(Some(e));
        ouvert_clore.set(true);
    });
    let demander_retirer = Callback::new(move |(e, m): (EquipeDto, uuid::Uuid)| {
        a_retirer.set(Some((e, m)));
        ouvert_retirer.set(true);
    });
    let clore = Callback::new(move |_| {
        if let Some(e) = a_clore.get_untracked() {
            ecriture.lancer(async move {
                session::client().clore_equipe(e.id, aujourdhui()).await?;
                Ok("Équipe close.".to_string())
            });
        }
    });
    let retirer = Callback::new(move |_| {
        if let Some((e, m)) = a_retirer.get_untracked() {
            ecriture.lancer(async move {
                session::client()
                    .terminer_membre_equipe(e.id, m, aujourdhui())
                    .await?;
                Ok("Membre retiré de l'équipe.".to_string())
            });
        }
    });
    let msg_clore =
        Signal::derive(move || a_clore.get().map(|e| phrase_clore(&e)).unwrap_or_default());
    let msg_retirer = Signal::derive(move || {
        a_retirer
            .get()
            .and_then(|(e, id)| {
                e.membres
                    .iter()
                    .find(|m| m.id == id)
                    .map(|m| phrase_terminer_membre(&e, m))
            })
            .unwrap_or_default()
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_gerer_equipes().then(|| view! {
            {match refs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du formulaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
                Some(Ok((types, _))) => view! { <Creation types=types ecriture=ecriture/> }.into_any(),
            }}
        })}
        <section class="eqp-section" aria-labelledby="eqp-liste">
            <h2 id="eqp-liste" class="vs-section-titre">"Équipes de l'établissement"</h2>
            <Case id="eqp-closes" libelle="Afficher aussi les équipes terminées" coche=avec_closes/>
            {move || match equipes.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des équipes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| equipes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucune équipe" message="Aucune équipe ne correspond."/> }.into_any()
                }
                Some(Ok(l)) => {
                    let gerer = moteur.get().peut_gerer_equipes();
                    let agents = match refs.get() {
                        Some(Ok((_, a))) => a,
                        _ => Vec::new(),
                    };
                    view! {
                        <ul class="eqp-liste">
                            {l.into_iter().map(|e| view! {
                                <Equipe equipe=e agents=agents.clone() gerer=gerer ecriture=ecriture clore=demander_clore retirer=demander_retirer/>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        <ConfirmationDetaillee
            ouvert=ouvert_clore
            id="eqp-clore"
            titre="Clore l'équipe"
            message=msg_clore
            libelle_confirmer="Clore l'équipe"
            danger=true
            on_confirmer=clore
        />
        <ConfirmationDetaillee
            ouvert=ouvert_retirer
            id="eqp-retirer"
            titre="Retirer un membre"
            message=msg_retirer
            libelle_confirmer="Retirer de l'équipe"
            danger=true
            on_confirmer=retirer
        />
    }
}

#[component]
fn Equipe(
    equipe: EquipeDto,
    agents: Vec<AgentResumeDto>,
    gerer: bool,
    ecriture: Ecriture,
    clore: Callback<EquipeDto>,
    retirer: Callback<(EquipeDto, uuid::Uuid)>,
) -> impl IntoView {
    let modifiable = gerer && est_modifiable(&equipe);
    let ajoutables: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            agents_ajoutables(&equipe, &agents)
                .into_iter()
                .map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())),
        )
        .collect();
    let equipe_clore = equipe.clone();
    view! {
        <li class="eqp-ligne">
            <div class="eqp-ligne__tete">
                <strong>{equipe.libelle.clone()}</strong>
                <span>{equipe.type_libelle.clone()}</span>
                <Badge libelle=libelle_etat(&equipe.etat) ton=ton_etat(&equipe.etat)/>
            </div>
            <p class="texte-attenue">{caracteristiques(&equipe)}</p>
            <ul class="eqp-membres">
                {equipe.membres.iter().map(|m| {
                    let proposer = gerer && peut_terminer_membre(&equipe, m);
                    let e = equipe.clone();
                    let id = m.id;
                    view! {
                        <li class="eqp-membre">
                            <span>{nom_membre(m)}</span>
                            <span class="texte-attenue">{libelle_role(&m.role_dans_equipe)}</span>
                            {(!m.actif).then(|| view! { <Badge libelle="Ancien membre" ton=ent_web_ui::TonEtat::Neutre/> })}
                            {proposer.then(|| view! {
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| retirer.run((e.clone(), id)))>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {modifiable.then(|| view! {
                <AjoutMembre equipe_id=equipe.id options=ajoutables.clone() ecriture=ecriture/>
                <div class="eqp-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| clore.run(equipe_clore.clone()))>"Clore l'équipe"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn AjoutMembre(
    equipe_id: uuid::Uuid,
    options: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let role = RwSignal::new("membre".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match choix_agent(&agent.get_untracked()) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok(a) => {
                erreur.set(None);
                let r = role.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .ajouter_membre_equipe(equipe_id, a, &r)
                        .await?;
                    Ok("Membre ajouté.".to_string())
                });
            }
        }
    };
    view! {
        <form class="eqp-formulaire" on:submit=soumettre novalidate=true>
            <Selection id=format!("eqp-agent-{equipe_id}") libelle="Ajouter une personne" valeur=agent options=options/>
            <Selection id=format!("eqp-role-{equipe_id}") libelle="Rôle" valeur=role options=options_roles()/>
            {move || erreur.get().map(|m| view! { <p class="eqp-erreur" role="alert">{m}</p> })}
            <div class="eqp-actions">
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Creation(types: Vec<TypeEquipeDto>, ecriture: Ecriture) -> impl IntoView {
    let type_code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let diffusion = RwSignal::new(false);
    let annuaire = RwSignal::new(false);
    let confidentielle = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            types
                .iter()
                .filter(|t| !t.objet_eleve)
                .map(|t| (t.code.clone(), t.libelle.clone())),
        )
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = type_code.get_untracked();
        let l = libelle.get_untracked();
        match corps_creation(&t, &l) {
            Err(m) => erreur.set(Some(m.to_string())),
            Ok((t, l)) => {
                erreur.set(None);
                let (t, l) = (t.to_string(), l.to_string());
                let (d, a, c) = (
                    diffusion.get_untracked(),
                    annuaire.get_untracked(),
                    confidentielle.get_untracked(),
                );
                ecriture.lancer(async move {
                    let e = session::client().creer_equipe(&t, &l, d, a, c).await?;
                    Ok(format!("Équipe « {} » créée.", e.libelle))
                });
            }
        }
    };
    view! {
        <section class="eqp-section" aria-labelledby="eqp-creer">
            <h2 id="eqp-creer" class="vs-section-titre">"Créer une équipe"</h2>
            <form class="eqp-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="eqp-type" libelle="Type d'équipe" valeur=type_code options=options requis=true/>
                <ChampTexte id="eqp-libelle" libelle="Nom de l'équipe" valeur=libelle requis=true/>
                <Case id="eqp-diffusion" libelle="Liste de diffusion (messages à toute l'équipe)" coche=diffusion/>
                <Case id="eqp-annuaire" libelle="Visible dans l'annuaire" coche=annuaire/>
                <Case id="eqp-confidentielle" libelle="Confidentielle (visible de ses membres et de la direction)" coche=confidentielle/>
                <p class="texte-attenue">"Une équipe n'ouvre aucun droit. Les membres s'ajoutent ensuite, depuis la liste."</p>
                {move || erreur.get().map(|m| view! { <p class="eqp-erreur" role="alert">{m}</p> })}
                <div class="eqp-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer l'équipe"</Bouton>
                </div>
            </form>
        </section>
    }
}
