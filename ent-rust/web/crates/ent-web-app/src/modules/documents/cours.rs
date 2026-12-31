//! Ce qui est propre à un espace de cours, de groupe, de classe, d'équipe ou de projet : ouverture aux élèves, membres,
//! groupes, reprise d'un ancien espace ; et la création d'un projet ou de l'espace d'une classe.

use ent_web_api::{Collegue, EspaceDetail, MembreEffectif};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::espace::ChoixCollegue;
use super::modele::{libelle_role, motif_libelles, roles_options};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_complete, date_heure_paris};

/// Les types d'espace qui ont des membres calculés.
pub(super) fn a_un_cours(type_espace: &str) -> bool {
    matches!(
        type_espace,
        "cours" | "groupe" | "classe" | "equipe" | "projet" | "service" | "instance" | "delegues"
    )
}

#[component]
pub(super) fn CoursPanneau(detail: EspaceDetail, apres: Callback<()>) -> impl IntoView {
    let id = detail.espace.id;
    let animateur = detail.espace.role == "animateur";
    let etat = detail.espace.etat.clone();
    let type_espace = StoredValue::new(detail.espace.type_espace.clone());
    let membres =
        LocalResource::new(move || async move { session::client().espace_cours_membres(id).await });
    // Élèves en lecture seule ; la liste n'est demandée que par un animateur.
    let geles = LocalResource::new(move || async move {
        if animateur {
            session::client()
                .espaces_geles(id)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        membres.refetch();
        geles.refetch();
        apres.run(());
    }));
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new("ne_participe_plus".to_string());
    let ajout = RwSignal::new(None::<Collegue>);
    let role_ajout = RwSignal::new("contributeur".to_string());

    let ouvrir = move |_| {
        let d = date.get_untracked().parse().ok();
        ecriture.lancer(async move {
            let j = session::client().espace_cours_ouvrir(id, d).await?;
            Ok(format!(
                "Les élèves y ont accès à partir du {}.",
                date_complete(j)
            ))
        });
    };
    let ajouter = move |_| {
        let Some(c) = ajout.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Cherchez puis choisissez un collègue.".into()));
            return;
        };
        let role = role_ajout.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .espace_cours_ajouter(id, c.personne_id, &role)
                .await?;
            ajout.set(None);
            Ok(format!("{} a été ajouté(e).", c.nom_affiche))
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        {match etat.as_str() {
            "archive" => view! {
                <p>"Cet espace est archivé : il se lit mais ne se modifie plus."</p>
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().espace_cours_rouvrir(id).await?;
                    Ok("Espace rouvert.".to_string())
                }))>"Rouvrir"</Bouton>
            }.into_any(),
            e => {
                let ouvert = e == "ouvert";
                animateur.then(|| view! {
                    <h3>"Accès des élèves"</h3>
                    <p>{if ouvert { "L'espace est ouvert. Vous pouvez changer la date d'ouverture." } else { "Les élèves ne voient pas encore cet espace." }}</p>
                    <ChampTexte id="doc-ouverture" libelle="À partir du (vide : dès maintenant)" valeur=date genre="date"/>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir aux élèves"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().espace_cours_archiver(id).await?;
                        Ok("Espace archivé.".to_string())
                    }))>"Archiver l'espace"</Bouton>
                }).into_any()
            }
        }}

        <h3>"Membres"</h3>
        {animateur.then(|| view! { <Selection id="doc-motif" libelle="Motif en cas de retrait" valeur=motif options=motif_libelles()/> })}
        {move || match membres.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des membres…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| membres.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="documents__lignes">
                    {
                        let g = geles.get().unwrap_or_default();
                        l.into_iter().map(|m| {
                            let gele = g.contains(&m.personne_id);
                            view! { <LigneMembreCours m=m gele=gele espace=id animateur=animateur motif=motif ecriture=ecriture/> }
                        }).collect_view()
                    }
                </ul>
            }.into_any(),
        }}
        {animateur.then(|| view! {
            <h3>"Ajouter un collègue"</h3>
            <ChoixCollegue id="doc-cours-collegue" choisi=ajout/>
            <Selection id="doc-cours-role" libelle="Rôle" valeur=role_ajout options=roles_options()/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
            <h3>"Élèves arrivés en cours d'année"</h3>
            <p>"Ce qu'ils voient à leur arrivée :"</p>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().espace_cours_arrivants(id, false).await?;
                Ok("Les arrivants verront tout depuis la rentrée.".to_string())
            }))>"Tout depuis la rentrée"</Bouton>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                session::client().espace_cours_arrivants(id, true).await?;
                Ok("Les arrivants ne verront que ce qui suit leur arrivée.".to_string())
            }))>"Seulement depuis leur arrivée"</Bouton>
            <Reprise cible=id ecriture=ecriture/>
            {(type_espace.get_value() == "cours").then(|| view! { <Groupes espace=id ecriture=ecriture/> })}
            <Historique espace=id/>
        })}
    }
}

#[component]
fn LigneMembreCours(
    m: MembreEffectif,
    gele: bool,
    espace: Uuid,
    animateur: bool,
    motif: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let pid = m.personne_id;
    let eleve = m.est_eleve;
    let role = m.role.clone();
    let autre_role = if role == "lecteur" {
        "contributeur"
    } else {
        "lecteur"
    };
    view! {
        <li>
            {m.nom_affiche.clone()}
            <span class="documents__note">
                {libelle_role(&role)}
                {eleve.then_some(" · élève")}
                {gele.then_some(" · en lecture seule")}
                {m.origine.as_deref().map(|o| if o == "ajoute" { " · ajouté à la main" } else { " · automatique" })}
            </span>
            {animateur.then(|| view! {
                <span class="documents__actions">
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().espace_cours_role(espace, pid, autre_role).await?;
                        Ok("Rôle modifié.".to_string())
                    }))>{if autre_role == "lecteur" { "Passer en lecture" } else { "Laisser contribuer" }}</Bouton>
                    {eleve.then(|| view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().espaces_geler(espace, pid, !gele).await?;
                            Ok(if gele { "Élève de nouveau libre de déposer et commenter.".to_string() } else { "Élève mis en lecture seule.".to_string() })
                        }))>{if gele { "Lever la lecture seule" } else { "Suspendre ses dépôts" }}</Bouton>
                    })}
                    {(!eleve && role != "animateur").then(|| view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().espace_cours_transferer(espace, pid).await?;
                            Ok("L'animation lui est confiée.".to_string())
                        }))>"Confier l'animation"</Bouton>
                    })}
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                        let motif = motif.get_untracked();
                        ecriture.lancer(async move {
                            session::client().espace_cours_retirer(espace, pid, &motif).await?;
                            Ok("Membre retiré.".to_string())
                        })
                    })>"Retirer"</Bouton>
                </span>
            })}
        </li>
    }
}

/// Reprendre les dossiers d'un autre espace que j'anime (celui de l'an dernier, en général).
#[component]
fn Reprise(cible: Uuid, ecriture: Ecriture) -> impl IntoView {
    let sources = LocalResource::new(|| async { session::client().espaces().await });
    let choisi = RwSignal::new(String::new());
    view! {
        <h3>"Reprendre un ancien espace"</h3>
        {move || sources.get().and_then(Result::ok).map(|l| {
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(l.into_iter()
                .filter(|e| e.id != cible && e.role == "animateur" && a_un_cours(&e.type_espace))
                .map(|e| (e.id.to_string(), e.libelle)));
            view! { <Selection id="doc-reprise" libelle="Espace à reprendre" valeur=choisi options=options/> }
        })}
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            let Ok(source) = choisi.get_untracked().parse::<Uuid>() else {
                ecriture.erreur.set(Some("Choisissez l'espace à reprendre.".into()));
                return;
            };
            ecriture.lancer(async move {
                let n = session::client().espace_cours_reconduire(cible, source).await?;
                Ok(format!("{n} élément(s) repris."))
            });
        })>"Reprendre"</Bouton>
    }
}

#[component]
fn Groupes(espace: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nombre = RwSignal::new("2".to_string());
    let mode = RwSignal::new("alphabetique".to_string());
    let apercu = RwSignal::new(Vec::<Vec<MembreEffectif>>::new());
    let proposer = move |_| {
        let Ok(n) = nombre.get_untracked().parse::<usize>() else {
            ecriture
                .erreur
                .set(Some("Indiquez un nombre de groupes.".into()));
            return;
        };
        // La graine vient de l'horloge du navigateur : chaque nouvelle proposition mélange autrement.
        let graine = (mode.get_untracked() == "aleatoire")
            .then(|| chrono::Utc::now().timestamp_millis().unsigned_abs());
        spawn_local(async move {
            match session::client()
                .espace_groupes_apercu(espace, n, graine)
                .await
            {
                Ok(g) => {
                    ecriture.erreur.set(None);
                    apercu.set(g);
                }
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    };
    let creer = move |_| {
        let groupes: Vec<(String, Vec<Uuid>)> = apercu
            .get_untracked()
            .iter()
            .enumerate()
            .map(|(i, g)| {
                (
                    format!("Groupe {}", i + 1),
                    g.iter().map(|m| m.personne_id).collect(),
                )
            })
            .collect();
        ecriture.lancer(async move {
            let ids = session::client()
                .espace_groupes_creer(espace, groupes)
                .await?;
            apercu.set(Vec::new());
            Ok(format!("{} groupe(s) créé(s).", ids.len()))
        });
    };
    view! {
        <h3>"Groupes de travail"</h3>
        <ChampTexte id="doc-groupes-nombre" libelle="Nombre de groupes" valeur=nombre genre="number"/>
        <Selection id="doc-groupes-mode" libelle="Répartition" valeur=mode options=vec![
            ("alphabetique".to_string(), "Par ordre alphabétique".to_string()),
            ("aleatoire".to_string(), "Au hasard".to_string()),
        ]/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(proposer)>"Proposer"</Bouton>
        <ul class="documents__lignes">
            {move || apercu.get().into_iter().enumerate().map(|(i, g)| view! {
                <li>
                    <strong>{format!("Groupe {}", i + 1)}</strong>
                    <span class="documents__note">{g.into_iter().map(|m| m.nom_affiche).collect::<Vec<_>>().join(", ")}</span>
                </li>
            }).collect_view()}
        </ul>
        <Show when=move || !apercu.with(Vec::is_empty)>
            <Bouton variante=Variante::Primaire on_click=Callback::new(creer)>"Créer ces groupes"</Bouton>
        </Show>
    }
}

#[component]
fn Historique(espace: Uuid) -> impl IntoView {
    let voir = RwSignal::new(false);
    let lignes = LocalResource::new(move || {
        let demande = voir.get();
        async move {
            if demande {
                Some(session::client().espace_cours_historique(espace).await)
            } else {
                None
            }
        }
    });
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| voir.set(true))>"Historique des membres"</Bouton>
        {move || match lignes.get().flatten() {
            None => ().into_any(),
            Some(Err(e)) => view! { <p role="alert">{message_echec(e)}</p> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun changement enregistré."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="documents__lignes">
                    {l.into_iter().map(|x| view! {
                        <li>{date_heure_paris(x.le)}<span class="documents__note">{x.action}" "{x.detail}</span></li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Depuis la liste : un projet entre collègues, ou l'espace d'une de mes classes.
#[component]
pub(super) fn NouveauxEspaces(aller: Callback<Uuid>) -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes(aujourdhui()).await });
    let ancres = LocalResource::new(|| async { session::client().espaces_ancres().await });
    let ancre = RwSignal::new(String::new());
    let projet = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3>"Un projet"</h3>
        <ChampTexte id="doc-projet-nom" libelle="Nom du projet" valeur=projet/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            let nom = projet.get_untracked().trim().to_string();
            if nom.is_empty() {
                ecriture.erreur.set(Some("Donnez un nom au projet.".into()));
                return;
            }
            ecriture.lancer(async move {
                let id = session::client().espace_projet_creer(&nom).await?;
                aller.run(id);
                Ok("Projet créé.".to_string())
            });
        })>"Créer le projet"</Bouton>
        {move || classes.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| {
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(l.into_iter().map(|c| (c.id.to_string(), c.libelle)));
            view! {
                <h3>"L'espace d'une classe"</h3>
                <Selection id="doc-classe" libelle="Classe" valeur=classe options=options/>
                <p>"Les élèves et les professeurs de la classe y sont ajoutés automatiquement."</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let Ok(cid) = classe.get_untracked().parse::<Uuid>() else {
                        ecriture.erreur.set(Some("Choisissez une classe.".into()));
                        return;
                    };
                    ecriture.lancer(async move {
                        let id = session::client().espace_ancre_creer("classe", cid).await?;
                        aller.run(id);
                        Ok("Espace de la classe créé.".to_string())
                    });
                })>"Créer l'espace de la classe"</Bouton>
            }
        })}
        {move || ancres.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| {
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(l.iter().map(|a| (
                format!("{}:{}", a.genre, a.cible),
                format!("{} : {}", if a.genre == "service" { "Service" } else { "Instance" }, a.libelle),
            )));
            let liste = StoredValue::new(l);
            view! {
                <h3>"L'espace d'un service ou d'une instance"</h3>
                <Selection id="doc-ancre" libelle="Service ou instance" valeur=ancre options=options/>
                <p>"Les personnes du service, ou les membres en cours de l'instance, y sont ajoutés automatiquement. Vous en serez animateur."</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let choix = ancre.get_untracked();
                    let Some(a) = liste.get_value().into_iter().find(|a| format!("{}:{}", a.genre, a.cible) == choix) else {
                        ecriture.erreur.set(Some("Choisissez un service ou une instance.".into()));
                        return;
                    };
                    ecriture.lancer(async move {
                        let id = session::client().espace_ancre_possible_creer(&a).await?;
                        aller.run(id);
                        Ok("Espace créé.".to_string())
                    });
                })>"Créer l'espace"</Bouton>
            }
        })}
    }
}
