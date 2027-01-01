//! Socle 46, lots DEM2 à DEM6 : `/web/instances/elections` (CA et élections internes), `/web/instances/seances`,
//! `/web/instances/actes` et `/web/mes-instances` (électeurs et élus). Le serveur juge les droits et toutes les règles ;
//! les écrans proposent l'étape suivante et transmettent. Aucune saisie de vote électronique.

use ent_web_api::{
    ActeApplique, ActesAppliques, ApiError, Deliberation, ElectionDetail, ListeElection, Seance,
    SeanceDetail,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::modules::instances::date_saisie;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_ELECTIONS: &str = "/web/instances/elections";
pub const ADRESSE_SEANCES: &str = "/web/instances/seances";
pub const ADRESSE_ACTES: &str = "/web/instances/actes";

pub fn libelle_etat_election(etat: &str) -> &'static str {
    match etat {
        "ouverte" => "Corps électoral à arrêter",
        "liste_figee" => "Candidatures ouvertes",
        "candidatures_arretees" => "Vote en cours",
        "close" => "Vote clos, à dépouiller",
        "saisie" => "Saisie en cours",
        "ecart" => "Écart entre les deux saisies",
        "departage_requis" => "Égalité à départager",
        "calculee" => "Sièges calculés",
        "proclamee" => "Proclamée",
        "annulee" => "Annulée",
        _ => "État à préciser",
    }
}

pub fn libelle_etat_seance(etat: &str) -> &'static str {
    match etat {
        "preparation" => "En préparation",
        "convoquee" => "Convoquée",
        "ouverte" => "En séance",
        "close" => "Close",
        "annulee" => "Ajournée",
        _ => "État à préciser",
    }
}

pub fn libelle_etat_acte(d: &Deliberation) -> &'static str {
    match d.etat.as_str() {
        "rejetee" => "Rejetée",
        "retiree" => "Retirée",
        "annulee" => "Annulée",
        "transmise" if d.applicable => "Exécutoire",
        "transmise" => "Transmise",
        _ => "À transmettre",
    }
}

/// Écriture générique : `POST` puis message de réussite.
pub(crate) fn poster(ecr: Ecriture, chemin: String, corps: Value, message: &'static str) {
    ecr.lancer(async move {
        session::client().post_json(&chemin, corps).await?;
        Ok(message.to_string())
    });
}

/// Bouton d'action qui poste un corps fixe.
#[component]
fn Action(
    ecr: Ecriture,
    chemin: String,
    #[prop(optional)] corps: Option<Value>,
    libelle: &'static str,
    reussite: &'static str,
) -> impl IntoView {
    let corps = corps.unwrap_or_else(|| json!({}));
    view! {
        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on:click=move |_| poster(ecr, chemin.clone(), corps.clone(), reussite)>
            {libelle}
        </Bouton>
    }
}

fn nombre(texte: &str) -> Result<u32, String> {
    texte
        .trim()
        .parse()
        .map_err(|_| "Nombre entier positif ou nul attendu.".to_string())
}

// ───────────────────────────── Élections ─────────────────────────────

#[component]
pub fn PageElectionsCa() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().elections_ca().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Élections au conseil d'administration"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Élections au conseil d'administration et internes".to_string()
            sous_titre="Corps électoral calculé puis figé, listes, émargement, double saisie, sièges et mandats. Le vote électronique n'est pas activé.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune élection" message="Ouvrez la première élection ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|e| view! {
                    <li class="pile carte">
                        <a href=format!("{ADRESSE_ELECTIONS}/{}", e.id)>{e.libelle.clone()}</a>
                        " "<Badge libelle=libelle_etat_election(&e.etat) ton=TonEtat::Info/>
                        <p>{format!("{} · scrutin du {} · {} siège(s)", e.instance_libelle, e.date_scrutin.format("%d/%m/%Y"), e.sieges_titulaires)}</p>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
        <FormElection ecr=ecr/>
    }
}

#[component]
fn FormElection(ecr: Ecriture) -> impl IntoView {
    let instances = LocalResource::new(|| async {
        let c = session::client();
        match c.instances_annee_courante().await? {
            Some(a) => c.instances_liste(a.annee_id).await,
            None => Ok(Vec::new()),
        }
    });
    let instance = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let categorie = RwSignal::new("parents".to_string());
    let libelle = RwSignal::new("Élection des parents au conseil d'administration".to_string());
    let college = RwSignal::new(String::new());
    let sieges = RwSignal::new("5".to_string());
    let date = RwSignal::new(String::new());
    let suppleants = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(i), Ok(d), Ok(n)) = (
            instance.get_untracked().parse::<Uuid>(),
            date_saisie(&date.get_untracked()),
            nombre(&sieges.get_untracked()),
        ) else {
            return erreur.set(Some(
                "Choisissez l'instance, le nombre de sièges et la date (AAAA-MM-JJ).".into(),
            ));
        };
        let cat = categorie.get_untracked();
        let src = source.get_untracked().parse::<Uuid>().ok();
        if cat == "membres_instance" && src.is_none() {
            return erreur.set(Some("Indiquez l'instance dont les membres votent.".into()));
        }
        erreur.set(None);
        let col = college.get_untracked();
        poster(
            ecr,
            "/elections-ca".into(),
            json!({
                "instance_id": i, "categorie": cat, "libelle": libelle.get_untracked(),
                "college_code": (!col.trim().is_empty()).then(|| col.trim().to_string()),
                "sieges_titulaires": n, "date_scrutin": d, "suppleants": suppleants.get_untracked(),
                "source_instance_id": src.filter(|_| cat == "membres_instance"),
            }),
            "Élection ouverte.",
        );
    };
    view! {
        <details>
            <summary>"Ouvrir une élection"</summary>
            {move || match instances.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| instances.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(l.iter().map(|i| (i.id.to_string(), i.libelle.clone())));
                    let sources = o.clone();
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <Selection id="el-instance" libelle="Instance à pourvoir" valeur=instance options=o/>
                            <Selection id="el-categorie" libelle="Qui vote" valeur=categorie options=vec![
                                ("parents".into(), "Parents d'élèves".into()),
                                ("personnels_enseignement".into(), "Personnels d'enseignement et d'éducation".into()),
                                ("personnels_atss".into(), "Personnels administratifs, sociaux et techniques".into()),
                                ("eleves_classes".into(), "Élèves des classes".into()),
                                ("membres_instance".into(), "Membres d'une instance".into()),
                                ("libre".into(), "Liste saisie à la main".into()),
                            ]/>
                            <Selection id="el-source" libelle="Instance dont les membres votent" valeur=source options=sources/>
                            <ChampTexte id="el-libelle" libelle="Intitulé" valeur=libelle requis=true/>
                            <ChampTexte id="el-college" libelle="Collège des sièges" valeur=college aide="Vide : déduit de « Qui vote ». Sinon parents, personnels_enseignement, personnels_atss, eleves…"/>
                            <ChampTexte id="el-sieges" libelle="Sièges titulaires" valeur=sieges requis=true/>
                            <ChampTexte id="el-date" libelle="Date du scrutin" valeur=date aide="AAAA-MM-JJ" requis=true/>
                            <Case id="el-suppleants" libelle="Avec suppléants" coche=suppleants/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Ouvrir l'élection"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </details>
    }
}

#[component]
pub fn PageElectionCa() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let detail = LocalResource::new(move || {
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().election_ca(i).await,
                None => Err(ApiError::Introuvable("élection invalide".into())),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| detail.refetch()));
    view! {
        <Title text="Élection"/>
        <p><a href=ADRESSE_ELECTIONS>"Retour aux élections"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Election d=d ecr=ecr/> }.into_any(),
        }}
    }
}

#[component]
fn Election(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let e = d.election.clone();
    let base = format!("/elections-ca/{}", e.id);
    let etat = e.etat.clone();
    view! {
        <EnTetePage
            surtitre=e.instance_libelle.clone()
            titre=e.libelle.clone()
            sous_titre=format!("Scrutin du {} · liste électorale le {} · candidatures jusqu'au {}",
                e.date_scrutin.format("%d/%m/%Y"), e.liste_le.format("%d/%m/%Y"), e.candidatures_le.format("%d/%m/%Y"))
        />
        <p><Badge libelle=libelle_etat_election(&etat) ton=TonEtat::Info/>
            {format!(" {} inscrit(s), {} émargement(s), {} fiche(s) à vérifier.", d.inscrits, d.emarges, d.anomalies)}</p>
        {e.empreinte.clone().map(|h| view! { <p>{format!("Empreinte de la liste figée : {}…", h.chars().take(16).collect::<String>())}</p> })}
        <div class="fgc-actions">
            {(etat == "ouverte").then(|| view! {
                <Action ecr=ecr chemin=format!("{base}/corps") libelle="Calculer le corps électoral" reussite="Corps électoral calculé."/>
                <Action ecr=ecr chemin=format!("{base}/figer") libelle="Figer la liste électorale" reussite="Liste figée."/>
            })}
            {(etat == "liste_figee").then(|| view! { <Action ecr=ecr chemin=format!("{base}/etape/arreter_candidatures") libelle="Arrêter les candidatures" reussite="Candidatures arrêtées."/> })}
            {(etat == "candidatures_arretees").then(|| view! { <Action ecr=ecr chemin=format!("{base}/etape/clore") libelle="Clore le vote" reussite="Vote clos."/> })}
            {["saisie", "departage_requis"].contains(&etat.as_str()).then(|| view! { <Action ecr=ecr chemin=format!("{base}/calcul") libelle="Calculer les sièges" reussite="Sièges calculés."/> })}
            {(etat == "calculee").then(|| view! { <Action ecr=ecr chemin=format!("{base}/proclamation") libelle="Proclamer les résultats" reussite="Résultats proclamés, mandats créés."/> })}
            {(etat == "proclamee").then(|| view! { <Action ecr=ecr chemin=format!("{base}/reprise") libelle="Reprendre pour l'année en cours" reussite="Élection rouverte pour l'année en cours : choisissez les classes puis calculez le corps électoral."/> })}
            {(!["proclamee", "annulee"].contains(&etat.as_str())).then(|| view! { <Action ecr=ecr chemin=format!("{base}/etape/annuler") libelle="Annuler l'élection" reussite="Élection annulée."/> })}
        </div>
        {(etat != "annulee").then(|| view! { <Action ecr=ecr chemin=format!("{base}/agenda") libelle="Inscrire les dates à l'agenda (brouillons)" reussite="Trois brouillons créés à l'agenda : publiez-les pour les rendre visibles."/> })}
        {(etat != "annulee").then(|| view! { <CorpsElectoral id=e.id etat=etat.clone() ecr=ecr urne=e.urne correspondance=e.correspondance/> })}
        {["ouverte", "liste_figee", "candidatures_arretees"].contains(&etat.as_str()).then(|| view! { <PersonneManquante id=e.id figee=etat != "ouverte" ecr=ecr/> })}
        <Candidatures d=d.clone() ecr=ecr/>
        {["close", "saisie", "ecart"].contains(&etat.as_str()).then(|| view! { <Saisie d=d.clone() ecr=ecr/> })}
        {(etat == "departage_requis").then(|| view! { <Departage d=d.clone() ecr=ecr/> })}
        {e.explication.clone().map(|x| view! { <section aria-label="Calcul des sièges"><h2 class="vs-section-titre">"Calcul des sièges"</h2><p class="inst-texte">{x}</p></section> })}
        {(!d.elus.is_empty()).then(|| view! {
            <section aria-label="Élus"><h2 class="vs-section-titre">"Élus"</h2>
                <ul class="jvs-liste">{d.elus.iter().map(|s| view! { <li>{format!("{} {} : {} ({})", if s.qualite == "titulaire" { "Titulaire" } else { "Suppléant" }, s.rang, s.nom, s.liste_libelle)}</li> }).collect_view()}</ul>
            </section>
        })}
        <Reclamations d=d.clone() ecr=ecr/>
        {["liste_figee", "candidatures_arretees", "proclamee"].contains(&etat.as_str()).then(|| view! { <crate::modules::instances_dossier::MaterielScrutin d=d.clone() ecr=ecr/> })}
        <crate::modules::instances_dossier::VieScrutin d=d.clone() ecr=ecr/>
        <crate::modules::campagne_espace::CanalListes election=e.id organise=true/>
        <crate::modules::instances_dem4::Conservation scrutin=e.date_scrutin/>
        {(etat == "proclamee").then(|| view! { <RecoursSection d=d.clone() ecr=ecr/> })}
        {["proclamee", "calculee"].contains(&etat.as_str()).then(|| view! { <ProcesVerbalElection id=e.id/> })}
    }
}

#[component]
fn CorpsElectoral(
    id: Uuid,
    etat: String,
    ecr: Ecriture,
    urne: bool,
    correspondance: bool,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let voir = ouvert.get();
        async move {
            if voir {
                session::client().election_electeurs(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let relire = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let afficher = Callback::new(move |_| {
        relire.lancer(async move {
            let octets = session::client().election_affichage(id).await?;
            crate::noyau::telechargement::enregistrer_telechargement(
                "liste-electorale.txt",
                "text/plain",
                &octets,
            )
            .map_err(ApiError::Invalide)?;
            Ok("Feuille d'affichage téléchargée.".to_string())
        });
    });
    let journal = LocalResource::new(move || {
        let voir = ouvert.get();
        async move {
            if voir {
                session::client().election_acces(id).await.ok()
            } else {
                None
            }
        }
    });
    let vote = etat == "candidatures_arretees" || etat == "close";
    let retirable = etat == "ouverte";
    let _ = ecr;
    view! {
        <section class="fgc-section" aria-label="Liste électorale">
            <Case id="voir-liste" libelle="Afficher la liste électorale" coche=ouvert/>
            <RetourEcriture ecriture=relire/>
            {move || ouvert.get().then(|| view! { <Bouton variante=Variante::Secondaire en_cours=relire.en_cours on_click=afficher>"Télécharger la feuille à afficher"</Bouton> })}
            {move || match journal.get() {
                Some(Some(l)) => Some(view! {
                    <details>
                        <summary>"Qui a ouvert cette liste (douze mois)"</summary>
                        <ul>{l.into_iter().map(|a| view! { <li>{format!("{} : {}", crate::noyau::temps::date_heure_paris(a.cree_le), a.auteur)}</li> }).collect_view()}</ul>
                    </details>
                }),
                _ => None,
            }}
            {move || match liste.get() {
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Liste vide" message="Calculez le corps électoral."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <table class="fgc-tableau">
                        <caption>"Électeurs"</caption>
                        <thead><tr><th scope="col">"Nom"</th><th scope="col">"À vérifier"</th><th scope="col">"Action"</th></tr></thead>
                        <tbody>{l.into_iter().filter(|x| !x.retire).map(|x| {
                            let base = format!("/elections-ca/{id}");
                            let eid = x.id;
                            view! {
                                <tr>
                                    <td>{x.nom.clone()}</td>
                                    <td>{x.anomalie.clone().unwrap_or_default()}</td>
                                    <td>
                                        {retirable.then(|| view! { <Action ecr=relire chemin=format!("{base}/electeurs/{eid}/retrait") libelle="Retirer" reussite="Électeur retiré."/> })}
                                        {(vote && !x.emarge && urne).then(|| view! { <Action ecr=relire chemin=format!("{base}/emargement") corps=json!({"electeur_id": eid, "modalite": "urne"}) libelle="Émarger (urne)" reussite="Émargement enregistré."/> })}
                                        {(vote && !x.emarge && correspondance).then(|| view! { <Action ecr=relire chemin=format!("{base}/emargement") corps=json!({"electeur_id": eid, "modalite": "correspondance"}) libelle="Pli reçu" reussite="Émargement enregistré."/> })}
                                        {x.emarge.then(|| view! { <Badge libelle="A voté" ton=TonEtat::Ok/> })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}</tbody>
                    </table>
                }.into_any(),
                Some(Ok(None)) | None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            }}
        </section>
    }
}

/// Ajoute une personne à la liste tant qu'elle n'est pas figée ; ensuite, dépose une réclamation en son nom (R-IVD5).
#[component]
fn PersonneManquante(id: Uuid, figee: bool, ecr: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let trouvees = RwSignal::new(None::<Vec<(Uuid, String)>>);
    let recherche = Ecriture::nouveau(Callback::new(|_| ()));
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = texte.get_untracked();
        recherche.lancer(async move {
            let l = session::client().personnes_rechercher(q.trim()).await?;
            let l: Vec<(Uuid, String)> = l
                .into_iter()
                .filter(|x| x.personne.fusionnee_dans.is_none())
                .map(|x| {
                    let prenom = x.personne.prenom.unwrap_or_default();
                    (
                        x.personne.id,
                        format!("{} {prenom}", x.personne.nom).trim().to_string(),
                    )
                })
                .collect();
            let n = l.len();
            trouvees.set(Some(l));
            Ok(format!("{n} fiche(s) trouvée(s)."))
        });
    };
    view! {
        <details>
            <summary>{if figee { "Une personne manque sur la liste figée" } else { "Ajouter une personne à la liste" }}</summary>
            {figee.then(|| view! { <p>"La liste est figée : une réclamation est déposée au nom de la personne, puis vous la tranchez ci-dessous."</p> })}
            <form class="fgc-formulaire" role="search" on:submit=chercher novalidate=true>
                <ChampTexte id="el-personne" libelle="Nom de la personne" valeur=texte aide="Deux lettres au moins." requis=true/>
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=recherche.en_cours>"Rechercher"</Bouton></div>
            </form>
            <RetourEcriture ecriture=recherche/>
            <ul class="jvs-liste">{move || trouvees.get().unwrap_or_default().into_iter().map(|(p, nom)| {
                let (chemin, corps, message) = if figee {
                    (format!("/elections-ca/{id}/reclamations"), json!({ "objet": "Personne absente de la liste électorale", "personne_id": p }), "Réclamation déposée.")
                } else {
                    (format!("/elections-ca/{id}/electeurs"), json!({ "personne_id": p }), "Personne ajoutée à la liste.")
                };
                view! {
                    <li>
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours libelle_accessible=format!("Choisir {nom}")
                            on:click=move |_| poster(ecr, chemin.clone(), corps.clone(), message)>{nom.clone()}</Bouton>
                    </li>
                }
            }).collect_view()}</ul>
        </details>
    }
}

fn texte_liste(l: &ListeElection) -> String {
    let noms = l
        .candidats
        .iter()
        .map(|c| c.nom.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    match l.voix {
        Some(v) => format!("{}. {} ({noms}) : {v} voix", l.numero, l.libelle),
        None => format!("{}. {} ({noms})", l.numero, l.libelle),
    }
}

#[component]
fn Candidatures(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let depot = d.election.etat == "liste_figee";
    view! {
        <section class="fgc-section" aria-label="Candidatures">
            <h2 class="vs-section-titre">"Candidatures"</h2>
            {if d.listes.is_empty() {
                view! { <EtatVide titre="Aucune candidature" message="Les candidatures se déposent une fois la liste électorale figée."/> }.into_any()
            } else {
                view! { <ul class="jvs-liste">{d.listes.iter().map(|l| {
                    let lid = l.id;
                    let profession = l.profession_foi.clone();
                    view! {
                        <li class="pile carte">
                            <p>{texte_liste(l)}{(l.etat != "recevable" && l.etat != "deposee").then(|| format!(" · {}", l.etat))}</p>
                            {profession.map(|p| view! { <details><summary>"Profession de foi"</summary><p class="inst-texte">{p}</p></details> })}
                            {(depot && l.etat != "retiree").then(|| view! { <Action ecr=ecr chemin=format!("/elections-ca/listes/{lid}/statut") corps=json!({"etat": "retiree"}) libelle="Retirer" reussite="Candidature retirée."/> })}
                        </li>
                    }
                }).collect_view()}</ul> }.into_any()
            }}
            {depot.then(|| view! { <FormListe id=id ecr=ecr/> })}
        </section>
    }
}

#[component]
fn FormListe(id: Uuid, ecr: Ecriture) -> impl IntoView {
    let electeurs =
        LocalResource::new(move || async move { session::client().election_electeurs(id).await });
    let choisi = RwSignal::new(String::new());
    let choisis = RwSignal::new(Vec::<(Uuid, String)>::new());
    let libelle = RwSignal::new(String::new());
    let profession = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c: Vec<Uuid> = choisis.get_untracked().iter().map(|(p, _)| *p).collect();
        if c.is_empty() || libelle.get_untracked().trim().is_empty() {
            return erreur.set(Some(
                "Donnez un nom à la liste et ajoutez au moins un candidat.".into(),
            ));
        }
        erreur.set(None);
        poster(
            ecr,
            format!("/elections-ca/{id}/listes"),
            json!({ "libelle": libelle.get_untracked(), "candidats": c, "profession_foi": profession.get_untracked() }),
            "Candidature déposée.",
        );
    };
    view! {
        <details>
            <summary>"Déposer une candidature"</summary>
            {move || match electeurs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| electeurs.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let noms: Vec<(Uuid, String)> = l.iter().filter(|x| !x.retire).map(|x| (x.personne_id, x.nom.clone())).collect();
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(noms.iter().map(|(p, n)| (p.to_string(), n.clone())));
                    let ajouter = move |_| {
                        if let Ok(p) = choisi.get_untracked().parse::<Uuid>() {
                            if let Some(n) = noms.iter().find(|(x, _)| *x == p) {
                                if !choisis.get_untracked().iter().any(|(x, _)| *x == p) {
                                    choisis.update(|c| c.push(n.clone()));
                                }
                            }
                        }
                    };
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <ChampTexte id="liste-nom" libelle="Nom de la liste ou de la candidature" valeur=libelle requis=true/>
                            <Selection id="liste-candidat" libelle="Candidat (dans l'ordre de la liste)" valeur=choisi options=o/>
                            <Bouton variante=Variante::Secondaire on:click=ajouter>"Ajouter ce candidat"</Bouton>
                            <ol>{move || choisis.get().into_iter().map(|(_, n)| view! { <li>{n}</li> }).collect_view()}</ol>
                            <Bouton variante=Variante::Secondaire on:click=move |_| choisis.set(Vec::new())>"Vider les candidats"</Bouton>
                            <ZoneTexte id="liste-profession" libelle="Profession de foi (facultative)" valeur=profession/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Déposer"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </details>
    }
}

#[component]
fn Saisie(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let listes: Vec<ListeElection> = d
        .listes
        .iter()
        .filter(|l| l.etat == "recevable")
        .cloned()
        .collect();
    let voix: Vec<(Uuid, RwSignal<String>)> = listes
        .iter()
        .map(|l| (l.id, RwSignal::new(String::new())))
        .collect();
    let (votants, blancs, nuls) = (
        RwSignal::new(String::new()),
        RwSignal::new("0".to_string()),
        RwSignal::new("0".to_string()),
    );
    let no = RwSignal::new(if d.saisies.contains(&1) {
        "2".to_string()
    } else {
        "1".to_string()
    });
    let erreur = RwSignal::new(None::<String>);
    let inscrits = d.inscrits;
    let champs = voix.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let lus: Result<Vec<Value>, String> = champs
            .iter()
            .map(|(l, v)| nombre(&v.get_untracked()).map(|n| json!({ "liste_id": l, "voix": n })))
            .collect();
        match (
            nombre(&votants.get_untracked()),
            nombre(&blancs.get_untracked()),
            nombre(&nuls.get_untracked()),
            lus,
        ) {
            (Ok(v), Ok(b), Ok(n), Ok(x)) => {
                erreur.set(None);
                poster(
                    ecr,
                    format!("/elections-ca/{id}/saisies/{}", no.get_untracked()),
                    json!({ "inscrits": inscrits, "votants": v, "blancs": b, "nuls": n, "voix": x }),
                    "Saisie enregistrée.",
                );
            }
            _ => erreur.set(Some("Tous les chiffres sont attendus.".into())),
        }
    };
    view! {
        <section class="fgc-section" aria-label="Dépouillement">
            <h2 class="vs-section-titre">"Dépouillement : saisie par deux personnes différentes"</h2>
            {(d.election.etat == "ecart").then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Les deux saisies ne concordent pas : la seconde personne ressaisit."/> })}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="saisie-no" libelle="Saisie" valeur=no options=vec![("1".into(), "Saisie n° 1".into()), ("2".into(), "Saisie n° 2".into())]/>
                <p>{format!("Inscrits : {inscrits}")}</p>
                <ChampTexte id="saisie-votants" libelle="Votants" valeur=votants/>
                <ChampTexte id="saisie-blancs" libelle="Bulletins blancs" valeur=blancs/>
                <ChampTexte id="saisie-nuls" libelle="Bulletins nuls" valeur=nuls/>
                {listes.into_iter().zip(voix).map(|(l, (lid, v))| view! {
                    <ChampTexte id=format!("voix-{lid}") libelle=format!("Voix : {}", l.libelle) valeur=v/>
                }).collect_view()}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer la saisie"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Departage(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let a: Vec<(Uuid, String)> = d
        .listes
        .iter()
        .filter(|l| d.a_departager.contains(&l.id))
        .map(|l| (l.id, texte_liste(l)))
        .collect();
    let premier = RwSignal::new(a.first().map(|x| x.0.to_string()).unwrap_or_default());
    let motif = RwSignal::new(String::new());
    let options: Vec<(String, String)> =
        a.iter().map(|(i, t)| (i.to_string(), t.clone())).collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(p) = premier.get_untracked().parse::<Uuid>() else {
            return;
        };
        let mut ordre = vec![p];
        ordre.extend(a.iter().map(|x| x.0).filter(|x| *x != p));
        poster(
            ecr,
            format!("/elections-ca/{id}/departage"),
            json!({ "ordre": ordre, "motif": motif.get_untracked() }),
            "Égalité départagée.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Égalité">
            <Alerte niveau=Niveau::Avertissement titre="Égalité sur un siège : désignez la candidature prioritaire et le motif (âge, tirage en présence du bureau)."/>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="dep-premier" libelle="Candidature prioritaire" valeur=premier options=options/>
                <ChampTexte id="dep-motif" libelle="Motif" valeur=motif requis=true/>
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Départager"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Reclamations(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    (!d.reclamations.is_empty()).then(|| view! {
        <section class="fgc-section" aria-label="Réclamations">
            <h2 class="vs-section-titre">"Réclamations sur la liste électorale"</h2>
            <ul class="jvs-liste">{d.reclamations.into_iter().map(|r| {
                let rid = r.id;
                view! {
                    <li class="pile carte">
                        <p>{format!("{} : {}", r.personne_nom, r.objet)}</p>
                        {match r.decision {
                            Some(x) => view! { <p>{if x == "acceptee" { "Acceptée" } else { "Rejetée" }}</p> }.into_any(),
                            None => view! {
                                <Action ecr=ecr chemin=format!("/elections-ca/reclamations/{rid}/decision") corps=json!({"acceptee": true}) libelle="Accepter (inscrite sur la liste)" reussite="Réclamation acceptée : la personne est sur la liste."/>
                                <Action ecr=ecr chemin=format!("/elections-ca/reclamations/{rid}/decision") corps=json!({"acceptee": true, "retirer": true}) libelle="Accepter et retirer de la liste" reussite="Réclamation acceptée : la personne ne vote plus."/>
                                <Action ecr=ecr chemin=format!("/elections-ca/reclamations/{rid}/decision") corps=json!({"acceptee": false}) libelle="Rejeter" reussite="Réclamation rejetée."/>
                            }.into_any(),
                        }}
                    </li>
                }
            }).collect_view()}</ul>
        </section>
    })
}

#[component]
fn RecoursSection(d: ElectionDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.election.id;
    let (auteur, objet) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/elections-ca/{id}/recours"),
            json!({ "depose_par": auteur.get_untracked(), "objet": objet.get_untracked(), "depose_le": aujourdhui() }),
            "Recours enregistré.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Recours">
            <h2 class="vs-section-titre">"Recours"</h2>
            {d.election.recours_jusqu_au.map(|x| view! { <p>{format!("Contestation possible jusqu'au {}.", x.format("%d/%m/%Y"))}</p> })}
            <ul class="jvs-liste">{d.recours.into_iter().map(|r| {
                let rid = r.id;
                view! {
                    <li class="pile carte">
                        <p>{format!("{} ({}) : {}", r.depose_par, r.depose_le.format("%d/%m/%Y"), r.objet)}</p>
                        {match r.decision {
                            Some(x) => view! { <p>{if x == "annulation" { "Élection annulée" } else { "Recours rejeté" }}</p> }.into_any(),
                            None => view! {
                                <Action ecr=ecr chemin=format!("/elections-ca/recours/{rid}/decision") corps=json!({"annulation": false}) libelle="Rejeter le recours" reussite="Recours rejeté."/>
                                <Action ecr=ecr chemin=format!("/elections-ca/recours/{rid}/decision") corps=json!({"annulation": true}) libelle="Annuler l'élection" reussite="Élection annulée, mandats clos."/>
                            }.into_any(),
                        }}
                    </li>
                }
            }).collect_view()}</ul>
            <details>
                <summary>"Enregistrer un recours"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <ChampTexte id="rec-auteur" libelle="Auteur" valeur=auteur requis=true/>
                    <ChampTexte id="rec-objet" libelle="Objet" valeur=objet requis=true/>
                    <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn ProcesVerbalElection(id: Uuid) -> impl IntoView {
    let voir = RwSignal::new(false);
    let pv = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if v {
                session::client().election_pv(id).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <section class="fgc-section" aria-label="Procès-verbal">
            <Case id="voir-pv" libelle="Afficher le procès-verbal à imprimer et signer" coche=voir/>
            {move || match pv.get() {
                Some(Ok(Some(p))) => view! { <pre class="inst-texte">{p.texte}</pre> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pv.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

// ───────────────────────────── Séances ─────────────────────────────

#[component]
pub fn PageSeances() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().seances().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Séances des instances"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Séances et ordres du jour".to_string()
            sous_titre="Convocation avec délai, présences, quorum recontrôlé à chaque vote, délibérations et procès-verbal.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune séance" message="Préparez la prochaine séance ci-dessous."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|s| view! {
                    <li class="pile carte">
                        <a href=format!("{ADRESSE_SEANCES}/{}", s.id)>{format!("{} · séance n° {}", s.instance_libelle, s.numero)}</a>
                        " "<Badge libelle=libelle_etat_seance(&s.etat) ton=TonEtat::Info/>
                        <p>{format!("{} à {}", s.date_seance.format("%d/%m/%Y"), s.heure)}</p>
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
        <FormSeance ecr=ecr/>
    }
}

#[component]
fn FormSeance(ecr: Ecriture) -> impl IntoView {
    let instances = LocalResource::new(|| async {
        let c = session::client();
        match c.instances_annee_courante().await? {
            Some(a) => c.instances_liste(a.annee_id).await,
            None => Ok(Vec::new()),
        }
    });
    let instance = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let heure = RwSignal::new("18:00".to_string());
    let lieu = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(i), Ok(d)) = (
            instance.get_untracked().parse::<Uuid>(),
            date_saisie(&date.get_untracked()),
        ) else {
            return erreur.set(Some(
                "Choisissez l'instance et la date (AAAA-MM-JJ).".into(),
            ));
        };
        let h = heure.get_untracked();
        if h.len() != 5 {
            return erreur.set(Some("Heure au format HH:MM.".into()));
        }
        erreur.set(None);
        let m = motif.get_untracked();
        poster(
            ecr,
            "/seances".into(),
            json!({ "instance_id": i, "date_seance": d, "heure": format!("{h}:00"), "lieu": lieu.get_untracked(),
                    "urgence": !m.trim().is_empty(), "motif_urgence": (!m.trim().is_empty()).then(|| m.trim().to_string()) }),
            "Séance créée.",
        );
    };
    view! {
        <details>
            <summary>"Préparer une séance"</summary>
            {move || match instances.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| instances.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(l.iter().map(|i| (i.id.to_string(), i.libelle.clone())));
                    view! {
                        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                            <Selection id="se-instance" libelle="Instance" valeur=instance options=o/>
                            <ChampTexte id="se-date" libelle="Date" valeur=date aide="AAAA-MM-JJ" requis=true/>
                            <ChampTexte id="se-heure" libelle="Heure" valeur=heure aide="HH:MM" requis=true/>
                            <ChampTexte id="se-lieu" libelle="Lieu" valeur=lieu/>
                            <ChampTexte id="se-motif" libelle="Motif d'urgence" valeur=motif aide="Laisser vide pour une convocation ordinaire."/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Créer la séance"</Bouton></div>
                        </form>
                    }.into_any()
                }
            }}
        </details>
    }
}

#[component]
pub fn PageSeance() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let detail = LocalResource::new(move || {
        let i = id.get();
        async move {
            match i {
                Some(i) => session::client().seance(i).await,
                None => Err(ApiError::Introuvable("séance invalide".into())),
            }
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| detail.refetch()));
    view! {
        <Title text="Séance"/>
        <p><a href=ADRESSE_SEANCES>"Retour aux séances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <SeanceVueEcran d=d ecr=ecr/> }.into_any(),
        }}
    }
}

#[component]
fn SeanceVueEcran(d: SeanceDetail, ecr: Ecriture) -> impl IntoView {
    let s = d.seance.clone();
    let base = format!("/seances/{}", s.id);
    let etat = s.etat.clone();
    let preparable = etat == "preparation" || etat == "convoquee";
    let en_seance = etat == "ouverte";
    let seance_id = s.id;
    let quorum = match (s.quorum_requis, d.quorum_atteint) {
        (Some(q), _) => format!("Quorum requis : {q} · membres comptés : {}", d.comptes),
        (None, Some(true)) => format!("Quorum atteint ({} membres comptés)", d.comptes),
        (None, Some(false)) => format!("Quorum non atteint ({} membres comptés)", d.comptes),
        (None, None) => format!(
            "Aucune règle de quorum définie ({} membres comptés)",
            d.comptes
        ),
    };
    view! {
        <EnTetePage
            surtitre=s.instance_libelle.clone()
            titre=format!("Séance n° {}", s.numero)
            sous_titre=format!("{} à {}", s.date_seance.format("%d/%m/%Y"), s.heure)
        />
        <p><Badge libelle=libelle_etat_seance(&etat) ton=TonEtat::Info/>" "{quorum}</p>
        <div class="fgc-actions">
            {(etat == "preparation").then(|| view! { <Action ecr=ecr chemin=format!("{base}/convocation") libelle="Convoquer les membres" reussite="Convocation envoyée."/> })}
            {(etat == "convoquee").then(|| view! { <Action ecr=ecr chemin=format!("{base}/ouverture") libelle="Ouvrir la séance" reussite="Séance ouverte."/> })}
            {preparable.then(|| view! { <Action ecr=ecr chemin=format!("{base}/ajournement") libelle="Ajourner" reussite="Séance ajournée."/> })}
            {preparable.then(|| view! { <crate::modules::instances_suite::AgendaSeance seance=seance_id ecr=ecr/> })}
            {en_seance.then(|| view! { <Action ecr=ecr chemin=format!("{base}/cloture") libelle="Clore la séance" reussite="Séance close."/> })}
        </div>
        <section class="fgc-section" aria-label="Ordre du jour">
            <h2 class="vs-section-titre">"Ordre du jour"</h2>
            {if d.points.is_empty() {
                view! { <EtatVide titre="Aucun point" message="Ajoutez les points avant de convoquer."/> }.into_any()
            } else {
                view! { <ol class="jvs-liste">{d.points.clone().into_iter().map(|p| {
                    let pid = p.id;
                    let votable = en_seance && (p.nature == "vote" || p.nature == "approbation_pv") && p.vote.is_none();
                    view! {
                        <li class="pile carte">
                            <p><strong>{p.intitule.clone()}</strong></p>
                            {p.projet_texte.clone().map(|t| view! { <p class="inst-texte">{t}</p> })}
                            {p.texte_amende.clone().map(|t| view! { <p class="inst-texte"><strong>"Amendé : "</strong>{t}</p> })}
                            {p.vote.clone().map(|v| view! { <p>{format!("Pour {}, contre {}, abstentions {}, refus {} : {}", v.pour, v.contre, v.abstentions, v.refus, if v.adopte { "adopté" } else { "rejeté" })}</p> })}
                            {preparable.then(|| view! { <Action ecr=ecr chemin=format!("/seances/points/{pid}/retrait") libelle="Retirer le point" reussite="Point retiré."/> })}
                            {(en_seance && p.nature == "vote" && p.vote.is_none()).then(|| view! { <crate::modules::instances_dossier::Amendement point=pid depart=p.texte_amende.clone().or_else(|| p.projet_texte.clone()).unwrap_or_default() ecr=ecr/> })}
                            {votable.then(|| view! {
                                <crate::modules::representants::VoteTablette seance=seance_id point=pid ecr=ecr/>
                            })}
                        </li>
                    }
                }).collect_view()}</ol> }.into_any()
            }}
            {preparable.then(|| view! { <FormPoint seance=s.id ecr=ecr/> })}
        </section>
        <crate::modules::instances_dossier::Dossier d=d.clone() ecr=ecr/>
        {(etat != "annulee").then(|| view! { <crate::modules::instances_dossier::Secretaire d=d.clone() ecr=ecr/> })}
        {(etat == "convoquee" || en_seance).then(|| view! { <Presences d=d.clone() ecr=ecr/> })}
        {en_seance.then(|| view! { <crate::modules::instances_dossier::Mouvements d=d.clone() ecr=ecr/> })}
        {(etat == "annulee" && s.convoquee_le.is_some()).then(|| view! { <SecondeConvocation seance=s.clone() ecr=ecr/> })}
        {(etat == "close").then(|| view! { <Pv seance=s.id texte=d.pv_texte.clone().unwrap_or_default() approuve=s.pv_etat == "approuve" ecr=ecr/> })}
        {(etat == "close" && s.pv_etat == "projet" && d.pv_texte.is_some()).then(|| if d.pv_diffuse {
            view! { <p>"Le projet de procès-verbal a été adressé aux membres."</p> }.into_any()
        } else {
            view! { <div class="fgc-actions"><Action ecr=ecr chemin=format!("{base}/pv/diffusion") libelle="Diffuser le projet aux membres" reussite="Projet diffusé."/></div> }.into_any()
        })}
    }
}

/// Quorum non réuni : nouvelle réunion, même ordre du jour, sans condition de quorum.
#[component]
fn SecondeConvocation(seance: Seance, ecr: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = date_saisie(&date.get_untracked()) else {
            return erreur.set(Some("Date au format AAAA-MM-JJ.".into()));
        };
        erreur.set(None);
        poster(
            ecr,
            "/seances".into(),
            json!({ "instance_id": seance.instance_id, "date_seance": d, "heure": format!("{}:00", seance.heure),
                    "lieu": seance.lieu.clone(), "sans_quorum_de": seance.id }),
            "Seconde réunion préparée avec le même ordre du jour : elle est dans la liste des séances, à convoquer.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Seconde convocation">
            <h2 class="vs-section-titre">"Le quorum n'était pas réuni ?"</h2>
            <p>"La seconde réunion reprend l'ordre du jour et siège sans quorum. Pour un conseil d'administration, elle se tient 5 à 8 jours après la première."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="se-seconde" libelle="Date de la seconde réunion" valeur=date aide="AAAA-MM-JJ" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Préparer la seconde réunion"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn FormPoint(seance: Uuid, ecr: Ecriture) -> impl IntoView {
    let intitule = RwSignal::new(String::new());
    let nature = RwSignal::new("vote".to_string());
    let objet = RwSignal::new("libre".to_string());
    let projet = RwSignal::new(String::new());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = nature.get_untracked();
        let o = (n == "vote").then(|| objet.get_untracked());
        poster(
            ecr,
            format!("/seances/{seance}/points"),
            json!({ "intitule": intitule.get_untracked(), "nature": n, "objet_type": o, "projet_texte": projet.get_untracked() }),
            "Point ajouté.",
        );
    };
    view! {
        <details>
            <summary>"Ajouter un point"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="pt-intitule" libelle="Intitulé" valeur=intitule requis=true/>
                <Selection id="pt-nature" libelle="Nature" valeur=nature options=vec![
                    ("vote".into(), "Soumis au vote".into()), ("information".into(), "Information".into()),
                    ("debat".into(), "Débat".into()), ("question_diverse".into(), "Question diverse".into())]/>
                <Selection id="pt-objet" libelle="Objet (points soumis au vote)" valeur=objet options=vec![
                    ("libre".into(), "Autre".into()), ("sortie".into(), "Voyage ou sortie".into()), ("tarif".into(), "Tarif".into()),
                    ("bareme".into(), "Barème".into()), ("budget".into(), "Budget".into()), ("dbm".into(), "Décision modificative".into()),
                    ("compte_financier".into(), "Compte financier".into()), ("reglement_interieur".into(), "Règlement intérieur".into()),
                    ("convention".into(), "Convention".into()), ("contrat".into(), "Contrat ou marché".into()), ("structure".into(), "Structure pédagogique".into()),
                    ("politique_documentaire".into(), "Politique documentaire".into()), ("projet_etablissement".into(), "Projet d'établissement".into()),
                    ("projet_cvl".into(), "Projet des élèves".into())]/>
                <ZoneTexte id="pt-projet" libelle="Projet de délibération" valeur=projet/>
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Ajouter"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
pub(crate) fn FormVote(point: Uuid, ecr: Ecriture) -> impl IntoView {
    let (pour, contre, abst, refus) = (
        RwSignal::new(String::new()),
        RwSignal::new("0".to_string()),
        RwSignal::new("0".to_string()),
        RwSignal::new("0".to_string()),
    );
    let secret = RwSignal::new(false);
    let nominative = RwSignal::new(false);
    let preponderante = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match (
            nombre(&pour.get_untracked()),
            nombre(&contre.get_untracked()),
            nombre(&abst.get_untracked()),
            nombre(&refus.get_untracked()),
        ) {
            (Ok(p), Ok(c), Ok(a), Ok(r)) => {
                erreur.set(None);
                poster(
                    ecr,
                    format!("/seances/points/{point}/vote"),
                    json!({ "pour": p, "contre": c, "abstentions": a, "refus": r, "secret": secret.get_untracked(),
                            "nominative": nominative.get_untracked(), "preponderante_pour": preponderante.get_untracked() }),
                    "Vote enregistré.",
                );
            }
            _ => erreur.set(Some("Les quatre totaux sont attendus.".into())),
        }
    };
    view! {
        <details>
            <summary>"Saisir le résultat du vote"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("pour-{point}") libelle="Pour" valeur=pour/>
                <ChampTexte id=format!("contre-{point}") libelle="Contre" valeur=contre/>
                <ChampTexte id=format!("abst-{point}") libelle="Abstentions" valeur=abst/>
                <ChampTexte id=format!("refus-{point}") libelle="Refus de vote" valeur=refus/>
                <Case id=format!("secret-{point}") libelle="Vote à bulletin secret" coche=secret/>
                <Case id=format!("nom-{point}") libelle="Délibération nominative (jamais publiée)" coche=nominative/>
                <Case id=format!("prep-{point}") libelle="Égalité tranchée par la voix du président" coche=preponderante/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer le vote"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn Presences(d: SeanceDetail, ecr: Ecriture) -> impl IntoView {
    let id = d.seance.id;
    let lignes: Vec<(Uuid, String, RwSignal<String>)> = d
        .membres
        .iter()
        .map(|m| {
            (
                m.mandat_id,
                m.nom.clone(),
                RwSignal::new(m.statut.clone().unwrap_or_else(|| "absent".into())),
            )
        })
        .collect();
    let envoi = lignes.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let p: Vec<Value> = envoi
            .iter()
            .map(|(m, _, s)| json!({ "mandat_id": m, "statut": s.get_untracked() }))
            .collect();
        poster(
            ecr,
            format!("/seances/{id}/presences"),
            json!({ "presences": p }),
            "Présences enregistrées.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Présences">
            <h2 class="vs-section-titre">"Présences"</h2>
            {if lignes.is_empty() {
                view! { <EtatVide titre="Aucun membre" message="La composition de l'instance est vide à la date de la séance."/> }.into_any()
            } else {
                view! {
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        {lignes.into_iter().map(|(m, nom, s)| view! {
                            <Selection id=format!("pres-{m}") libelle=nom valeur=s options=vec![
                                ("present".into(), "Présent".into()), ("excuse".into(), "Excusé".into()), ("absent".into(), "Absent".into())]/>
                        }).collect_view()}
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer les présences"</Bouton></div>
                    </form>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Pv(seance: Uuid, texte: String, approuve: bool, ecr: Ecriture) -> impl IntoView {
    let valeur = RwSignal::new(texte.clone());
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/seances/{seance}/pv"),
            json!({ "texte": valeur.get_untracked() }),
            "Projet de procès-verbal enregistré.",
        );
    };
    view! {
        <section class="fgc-section" aria-label="Procès-verbal">
            <h2 class="vs-section-titre">"Procès-verbal"</h2>
            {if approuve {
                view! { <p><Badge libelle="Approuvé" ton=TonEtat::Ok/></p><pre class="inst-texte">{texte}</pre> }.into_any()
            } else {
                view! {
                    <p>"Laisser vide puis enregistrer prépare la trame. Il sera approuvé à la séance suivante."</p>
                    <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                        <ZoneTexte id="pv-texte" libelle="Texte du procès-verbal" valeur=valeur/>
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecr.en_cours>"Enregistrer le projet"</Bouton></div>
                    </form>
                }.into_any()
            }}
        </section>
    }
}

// ───────────────────────────── Actes ─────────────────────────────

#[component]
pub fn PageActes() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ApiError>((
            c.deliberations().await?,
            c.actes_delais().await?,
            c.actes_appliques().await?,
        ))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Délibérations et actes"/>
        <EnTetePage
            surtitre="Vie démocratique".to_string()
            titre="Délibérations et actes".to_string()
            sous_titre="Transmission déclarée, date exécutoire calculée, publication des actes non nominatifs.".to_string()
        />
        <p><a href=crate::modules::instances::ADRESSE_INSTANCES>"Retour aux instances"</a></p>
        <RetourEcriture ecriture=ecr/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok((l, delais, appliques))) => view! {
                <ActesSansDeliberation vus=appliques ecr=ecr/>
                <p><a href="/web/api/deliberations/export" rel="external" download="registre-des-actes.csv">"Exporter le registre (CSV)"</a></p>
                {if l.is_empty() {
                    view! { <EtatVide titre="Aucune délibération" message="Elles naissent des votes en séance."/> }.into_any()
                } else {
                    view! { <ul class="jvs-liste">{l.into_iter().map(|d| view! { <Acte d=d ecr=ecr/> }).collect_view()}</ul> }.into_any()
                }}
                <details>
                    <summary>"Délais avant exécution (réglage de l'établissement)"</summary>
                    <ul class="jvs-liste">{delais.into_iter().map(|x| {
                        let v = RwSignal::new(x.delai_jours.to_string());
                        let objet = x.objet_type.clone();
                        let regler = move |ev: leptos::ev::SubmitEvent| {
                            ev.prevent_default();
                            if let Ok(n) = nombre(&v.get_untracked()) {
                                poster(ecr, "/deliberations/delais".into(), json!({ "objet_type": objet, "delai_jours": n }), "Délai réglé.");
                            }
                        };
                        view! {
                            <li><form class="fgc-formulaire" on:submit=regler novalidate=true>
                                <ChampTexte id=format!("delai-{}", x.objet_type) libelle=format!("{} (jours)", x.objet_type.replace('_', " ")) valeur=v/>
                                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Régler"</Bouton>
                            </form></li>
                        }
                    }).collect_view()}</ul>
                </details>
            }.into_any(),
        }}
    }
}

fn libelle_type_suivi(objet_type: &str) -> &'static str {
    match objet_type {
        "tarif" => "Grille tarifaire",
        "budget" => "Budget",
        "dbm" => "Décision modificative",
        _ => "Autre",
    }
}

/// IVD-209 : ce qui s'applique sans délibération exécutoire, à rattacher ou à justifier, et les cases de suivi.
#[component]
fn ActesSansDeliberation(vus: ActesAppliques, ecr: Ecriture) -> impl IntoView {
    view! {
        {(!vus.alertes.is_empty()).then(|| view! {
            <section class="fgc-section" aria-labelledby="actes-alerte">
                <h2 id="actes-alerte" class="vs-section-titre">"Appliqué sans délibération exécutoire"</h2>
                <ul class="jvs-liste">{vus.alertes.into_iter().map(|a| view! { <LigneActeSans a=a ecr=ecr/> }).collect_view()}</ul>
            </section>
        })}
        <details>
            <summary>"Actes à surveiller (réglage de l'établissement)"</summary>
            {vus.surveillances.into_iter().map(|s| {
                let objet = s.objet_type.clone();
                let coche = s.surveiller;
                view! {
                    <label class="fgc-case">
                        <input type="checkbox" checked=coche on:change=move |ev| {
                            poster(ecr, "/actes-appliques/surveillance".into(), json!({ "objet_type": objet, "surveiller": event_target_checked(&ev) }), "Réglage enregistré.");
                        }/>
                        " "{libelle_type_suivi(&s.objet_type)}
                    </label>
                }
            }).collect_view()}
        </details>
    }
}

#[component]
fn LigneActeSans(a: ActeApplique, ecr: Ecriture) -> impl IntoView {
    let deliberation = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let (objet_type, objet_id) = (a.objet_type.clone(), a.objet_id);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = deliberation.get_untracked();
        let r = reference.get_untracked().trim().to_string();
        if d.is_empty() == r.is_empty() {
            erreur.set(Some("Choisissez une délibération ou indiquez la référence d'une décision prise hors de l'ENT.".into()));
            return;
        }
        erreur.set(None);
        let corps = json!({
            "objet_type": objet_type, "objet_id": objet_id,
            "deliberation_id": (!d.is_empty()).then_some(d), "reference_externe": (!r.is_empty()).then_some(r),
        });
        poster(
            ecr,
            "/actes-appliques/rattachement".into(),
            corps,
            "Décision notée.",
        );
    };
    let detail = if a.motif == "pas_executoire" {
        "la délibération liée n'est pas encore exécutoire"
    } else {
        "aucune délibération liée"
    };
    let appliquee = a
        .applique_le
        .map(|d| format!(", depuis le {}", d.format("%d/%m/%Y")))
        .unwrap_or_default();
    let mut options = vec![(String::new(), "Aucune de la liste".to_string())];
    options.extend(
        a.candidates
            .iter()
            .map(|c| (c.id.to_string(), c.libelle.clone())),
    );
    let sans = a.motif == "sans_deliberation";
    let a_des_candidates = !a.candidates.is_empty();
    view! {
        <li>
            <strong>{format!("{} · {}", libelle_type_suivi(&a.objet_type), a.libelle)}</strong>
            {format!(" : {detail}{appliquee}.")}
            {sans.then(|| view! {
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    {a_des_candidates.then(|| view! {
                        <Selection id=format!("delib-{objet_id}") libelle="Délibération adoptée" valeur=deliberation options=options/>
                    })}
                    <ChampTexte id=format!("ref-{objet_id}") libelle="Ou référence d'une décision prise hors de l'ENT" valeur=reference/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Noter la décision"</Bouton></div>
                </form>
            })}
        </li>
    }
}

#[component]
fn Acte(d: Deliberation, ecr: Ecriture) -> impl IntoView {
    let id = d.id;
    let accuse = RwSignal::new(String::new());
    let transmettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        poster(
            ecr,
            format!("/deliberations/{id}/transmission"),
            json!({ "transmise_le": aujourdhui(), "accuse_ref": accuse.get_untracked() }),
            "Transmission enregistrée.",
        );
    };
    let publiable = d.applicable && !d.nominative && d.publiee_le.is_none();
    view! {
        <li class="pile carte">
            <p><strong>{format!("Délibération {} : {}", d.reference, d.intitule)}</strong>" "<Badge libelle=libelle_etat_acte(&d) ton=TonEtat::Info/></p>
            <p>{d.instance_libelle.clone()}</p>
            <details><summary>"Texte"</summary><p class="inst-texte">{d.texte.clone()}</p></details>
            {d.executoire_le.map(|x| view! { <p>{format!("Exécutoire le {}", x.format("%d/%m/%Y"))}</p> })}
            {(d.etat == "adoptee" && d.executoire_le.is_none()).then(|| view! {
                <form class="fgc-formulaire" on:submit=transmettre novalidate=true>
                    <ChampTexte id=format!("accuse-{id}") libelle="Référence de l'accusé de réception" valeur=accuse/>
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Déclarer transmise aujourd'hui"</Bouton>
                </form>
            })}
            {publiable.then(|| view! { <Action ecr=ecr chemin=format!("/deliberations/{id}/suivi") corps=json!({"publier": true}) libelle="Publier au registre" reussite="Acte publié."/> })}
            {d.publiee_le.map(|x| view! { <p>{format!("Publiée le {}", x.format("%d/%m/%Y"))}</p> })}
        </li>
    }
}

// ───────────────────────────── Mes instances ─────────────────────────────

#[component]
pub fn PageMesInstances() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ApiError>((
            c.mes_elections().await?,
            c.mes_seances().await?,
            c.deliberations_publiees().await?,
        ))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <Title text="Mes instances"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Mes instances".to_string()
            sous_titre="Les élections où vous votez, les séances où vous siégez et les actes publiés.".to_string()
        />
        <p><a href=crate::modules::vie_eleves::ADRESSE_MES_PROJETS>"Mes projets (CVL, CVC)"</a></p>
        <p><a href=crate::modules::espace_elu::ADRESSE_ANNUAIRE>"Annuaire des élus"</a></p>
        <p><a href=crate::modules::representants::ADRESSE_REPRESENTANTS>"Représentants des parents"</a></p>
        <RetourEcriture ecriture=ecr/>
        <crate::modules::instances_suite::MesScrutins/>
        <crate::modules::campagne_espace::EspacesDelegues/>
        <crate::modules::instances_dem4::MesDonneesElectorales/>
        <crate::modules::representants::MesVotesSeance/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((el, se, actes))) => view! {
                <section class="fgc-section" aria-label="Élections">
                    <h2 class="vs-section-titre">"Élections"</h2>
                    {if el.is_empty() { view! { <EtatVide titre="Aucune élection" message="Vous n'êtes électeur d'aucune élection en cours."/> }.into_any() } else {
                        view! { <ul class="jvs-liste">{el.into_iter().map(|m| {
                            let id = m.election.id;
                            let objet = RwSignal::new(String::new());
                            let reclamable = ["liste_figee", "candidatures_arretees"].contains(&m.election.etat.as_str());
                            let reclamer = move |ev: leptos::ev::SubmitEvent| {
                                ev.prevent_default();
                                poster(ecr, format!("/mes-instances/elections/{id}/reclamation"), json!({ "objet": objet.get_untracked() }), "Réclamation envoyée.");
                            };
                            view! {
                                <li class="pile carte">
                                    <p><strong>{m.election.libelle.clone()}</strong>" "<Badge libelle=libelle_etat_election(&m.election.etat) ton=TonEtat::Info/></p>
                                    <p>{format!("Scrutin du {}", m.election.date_scrutin.format("%d/%m/%Y"))}</p>
                                    <ul>{m.listes.iter().map(|l| view! { <li>{texte_liste(l)}{l.profession_foi.clone().map(|p| view! { <details><summary>"Profession de foi"</summary><p class="inst-texte">{p}</p></details> })}</li> }).collect_view()}</ul>
                                    <crate::modules::campagne_espace::CanalListes election=id organise=false/>
                                    {(!m.elus.is_empty()).then(|| view! { <p>"Élus : "{m.elus.iter().map(|x| x.nom.clone()).collect::<Vec<_>>().join(", ")}</p> })}
                                    {m.ma_reclamation.clone().map(|x| view! { <p>{format!("Votre réclamation : {x}")}</p> })}
                                    {m.accord_attendu.then(|| view! {
                                        <p>"Une candidature à votre nom attend votre accord."</p>
                                        <Action ecr=ecr chemin=format!("/elections-ca/{id}/accord") libelle="J'accepte ma candidature" reussite="Accord enregistré."/>
                                    })}
                                    {reclamable.then(|| view! {
                                        <details><summary>"Signaler une erreur sur la liste électorale"</summary>
                                            <form class="fgc-formulaire" on:submit=reclamer novalidate=true>
                                                <ChampTexte id=format!("recl-{id}") libelle="Objet" valeur=objet requis=true/>
                                                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Envoyer"</Bouton>
                                            </form>
                                        </details>
                                    })}
                                </li>
                            }
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
                <section class="fgc-section" aria-label="Séances">
                    <h2 class="vs-section-titre">"Mes séances"</h2>
                    {if se.is_empty() { view! { <EtatVide titre="Aucune séance" message="Aucune convocation en cours."/> }.into_any() } else {
                        view! { <ul class="jvs-liste">{se.into_iter().map(|d| view! {
                            <li class="pile carte">
                                <p><strong>{format!("{} · séance n° {}", d.seance.instance_libelle, d.seance.numero)}</strong>" "<Badge libelle=libelle_etat_seance(&d.seance.etat) ton=TonEtat::Info/></p>
                                <p>{format!("{} à {}", d.seance.date_seance.format("%d/%m/%Y"), d.seance.heure)}{d.seance.lieu.clone().map(|l| format!(" · {l}"))}</p>
                                <crate::modules::instances_dossier::LecturePieces pieces=d.pieces.clone() ecr=ecr/>
                                <ol>{d.points.iter().map(|p| view! { <li>{p.intitule.clone()}{p.vote.clone().map(|v| if v.adopte { " : adopté" } else { " : rejeté" })}</li> }).collect_view()}</ol>
                                {d.pv_texte.clone().map(|t| view! { <details><summary>{if d.seance.pv_etat == "approuve" { "Procès-verbal" } else { "Projet de procès-verbal" }}</summary><pre class="inst-texte">{t}</pre></details> })}
                            </li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
                <section class="fgc-section" aria-label="Actes publiés">
                    <h2 class="vs-section-titre">"Actes publiés"</h2>
                    {if actes.is_empty() { view! { <EtatVide titre="Aucun acte" message="Aucun acte publié pour le moment."/> }.into_any() } else {
                        view! { <ul class="jvs-liste">{actes.into_iter().map(|a| view! {
                            <li class="pile carte"><p><strong>{format!("{} : {}", a.reference, a.intitule)}</strong></p><p class="inst-texte">{a.texte.clone()}</p></li>
                        }).collect_view()}</ul> }.into_any()
                    }}
                </section>
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_nombres() {
        assert_eq!(
            libelle_etat_election("ecart"),
            "Écart entre les deux saisies"
        );
        assert_eq!(libelle_etat_seance("annulee"), "Ajournée");
        assert_eq!(nombre(" 12 "), Ok(12));
        assert!(nombre("-1").is_err());
    }
}
