//! Composition des cercles du suivi (SO1, SOC-100 à 102, 108, 240) : membres de chaque cercle, adultes de confiance, levée d'un
//! empêchement et journal des accès. Le serveur juge chaque geste ; un refus s'affiche tel quel.

use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{libelle_motif_empechement, libelle_role_cercle, options_motif_empechement};
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

const CERCLES: [(&str, &str); 5] = [
    ("protection", "Cellule protection"),
    ("psy", "Psychologue"),
    ("social", "Service social"),
    ("veille", "Cellule de veille"),
    ("commission", "Commission du fonds social"),
];

const ROLES_CERCLE: [&str; 4] = ["titulaire", "remplacant", "delegue", "membre"];

/// Recherche d'un agent : `on_choisir` reçoit l'identifiant de l'agent (et non du compte) et son nom.
#[component]
fn ChoixAgent(
    #[prop(into)] id: String,
    action: &'static str,
    on_choisir: Callback<(Uuid, String)>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let trouves = RwSignal::new(None::<Vec<(Uuid, String)>>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        if q.trim().chars().count() < 2 {
            erreur.set(Some("Saisissez au moins 2 caractères.".into()));
            return;
        }
        erreur.set(None);
        spawn_local(async move {
            match session::client().annuaire_personnel(&q, "actif").await {
                Ok(l) => trouves.set(Some(
                    l.into_iter().map(|a| (a.agent_id, a.nom_affiche)).collect(),
                )),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <form role="search" on:submit=chercher novalidate>
            <ChampTexte id=id libelle="Nom de la personne" valeur=texte genre="search" erreur=Signal::derive(move || erreur.get()) autocomplete="off"/>
            <Bouton soumettre=true>"Rechercher"</Bouton>
        </form>
        {move || trouves.get().map(|l| view! {
            <ul class="jvs-liste">{l.into_iter().map(|(agent, nom)| {
                let n = nom.clone();
                view! {
                    <li><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        trouves.set(None);
                        on_choisir.run((agent, n.clone()));
                    })>{format!("{action} {nom}")}</Bouton></li>
                }
            }).collect_view()}</ul>
        })}
    }
}

#[component]
pub(super) fn Cercles(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let cercle = RwSignal::new("protection".to_string());
    let membres = LocalResource::new(move || {
        version.get();
        let c = cercle.get();
        async move { session::client().suivi_membres(&c).await }
    });
    let role = RwSignal::new("titulaire".to_string());
    let ajouter = Callback::new(move |(agent, nom): (Uuid, String)| {
        let (c, r) = (cercle.get_untracked(), role.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .suivi_membre_ajouter(&c, agent, &r)
                .await
                .map(|()| format!("{nom} fait partie du cercle."))
        });
    });
    view! {
        <section aria-labelledby="suivi-cercles-titre">
            <h2 id="suivi-cercles-titre">"Cellules et cercles"</h2>
            <Selection id="suivi-cercle" libelle="Cercle" valeur=cercle
                options={CERCLES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            {move || match membres.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du cercle…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p class="texte-attenue">"La composition de ce cercle ne vous est pas ouverte."</p> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    {l.is_empty().then(|| view! { <EtatVide titre="Cercle non composé" message="Aucun membre n'est désigné."/> })}
                    <ul class="jvs-liste">{l.into_iter().map(|m| view! { <Membre m=m ecriture=ecriture/> }).collect_view()}</ul>
                    <Selection id="suivi-role" libelle="Rôle de la personne ajoutée" valeur=role
                        options={ROLES_CERCLE.iter().map(|r| (r.to_string(), libelle_role_cercle(r).to_string())).collect::<Vec<_>>()}/>
                    <ChoixAgent id="suivi-cercle-agent" action="Ajouter" on_choisir=ajouter/>
                    <Journal cercle=cercle.get_untracked()/>
                }.into_any(),
            }}
        </section>
        <Adultes version=version ecriture=ecriture/>
    }
}

#[component]
fn Membre(m: ent_web_api::MembreCercleDto, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("absence".to_string());
    let (id, agent, protection) = (m.id, m.agent_id, m.cercle == "protection");
    view! {
        <li class="jvs-ligne">
            <h3>{m.nom.clone()}</h3>
            <p>{format!("{} depuis le {}", libelle_role_cercle(&m.role_cercle), date_longue(m.du))}</p>
            {m.empeche.then(|| view! { <Badge libelle="Empêché" ton=TonEtat::Avertissement/> })}
            {m.empechement_id.map(|e| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().suivi_empechement_lever(e).await.map(|()| "Empêchement levé.".to_string())
                }))>"Lever l'empêchement"</Bouton>
            })}
            {(protection && !m.empeche).then(|| view! {
                <Selection id=format!("suivi-emp-{agent}") libelle="Motif d'empêchement" valeur=motif options=options_motif_empechement()/>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                    let mo = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().suivi_empechement_declarer(agent, &mo).await
                            .map(|_| format!("Empêchement déclaré ({}).", libelle_motif_empechement(&mo)))
                    });
                })>"Déclarer un empêchement"</Bouton>
            })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().suivi_membre_retirer(id).await.map(|()| "Membre retiré du cercle.".to_string())
            }))>"Retirer du cercle"</Bouton>
        </li>
    }
}

/// Journal des accès du cercle, à la demande : la consultation est elle-même tracée.
#[component]
fn Journal(cercle: String) -> impl IntoView {
    let voir = RwSignal::new(false);
    let journal = LocalResource::new(move || {
        let v = voir.get();
        let c = cercle.clone();
        async move {
            if !v {
                return Ok(None);
            }
            session::client().suivi_journal(&c).await.map(Some)
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| voir.set(true))>"Voir le journal des accès"</Bouton>
        {move || match journal.get() {
            Some(Ok(Some(l))) => view! {
                <ul>{l.into_iter().map(|a| view! {
                    <li>{format!("{} · {} · {} · {}", date_heure_paris(a.le), a.acteur_nom, a.casquette, a.categorie)}</li>
                }).collect_view()}</ul>
            }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p class="texte-attenue">"Le journal est réservé au titulaire du cercle et au DPO."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Adultes(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_adultes_confiance().await }
    });
    let designer = Callback::new(move |(agent, nom): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client()
                .suivi_adulte_designer(agent)
                .await
                .map(|()| format!("{nom} est adulte de confiance."))
        });
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) => view! {
                <section aria-labelledby="suivi-adultes-titre">
                    <h2 id="suivi-adultes-titre">"Adultes de confiance"</h2>
                    <p class="texte-attenue">"Les élèves peuvent leur adresser une demande."</p>
                    <ul class="jvs-liste">{l.into_iter().map(|a| {
                        let id = a.id;
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{} depuis le {}", a.nom, date_longue(a.du))}</p>
                                {(!a.peut_lire).then(|| view! {
                                    <p role="alert">"Cette personne n'a pas le droit de lire les demandes : elle n'est pas proposée aux élèves. Donnez-lui le droit « Suivi social : recevoir et répondre aux demandes des élèves » dans les rôles, ou retirez-la."</p>
                                })}
                                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().suivi_adulte_retirer(id).await.map(|()| "Désignation retirée.".to_string())
                                }))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                    <ChoixAgent id="suivi-adulte-agent" action="Désigner" on_choisir=designer/>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}
