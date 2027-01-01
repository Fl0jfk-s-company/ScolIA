//! Sujets confidentiels et copies d'une épreuve (EX7, EX8) : sections de `/web/examens/epreuves/:id` et page du
//! correcteur `/web/examens/mes-copies`. Le serveur décide (gestion, auteurs désignés, correcteur), journalise chaque
//! ouverture de sujet et ne donne l'identité d'une copie qu'après la levée de l'anonymat.

use std::collections::HashMap;

use ent_web_api::{AccesSujet, CopieExamen, MesCopiesEpreuve, SujetExamen};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardeExamens;
use crate::modules::cahier::fichiers::{lire_fichier_choisi, ouvrir_adresse, Lecture};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;
use crate::noyau::temps::date_heure_paris;

const VARIANTES: [(&str, &str); 6] = [
    ("standard", "Standard"),
    ("agrandi", "Agrandi"),
    ("police_adaptee", "Police adaptée"),
    ("braille", "Braille"),
    ("secours", "Secours"),
    ("corrige", "Corrigé"),
];

pub(super) fn libelle_variante(code: &str) -> &str {
    VARIANTES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

fn libelle_etat_sujet(code: &str) -> &'static str {
    match code {
        "depose" => "Déposé",
        "valide" => "Validé",
        "gele" => "Gelé",
        "compromis" => "Compromis",
        _ => "État inconnu",
    }
}

pub(super) fn empreinte_valide(e: &str) -> bool {
    e.len() == 64
        && e.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub(crate) async fn personnel() -> Vec<(Uuid, String)> {
    let mut v: Vec<(Uuid, String)> = session_web::client()
        .annuaire_personnel("", "actif")
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche)))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

pub(super) fn options_personnel(l: &[(Uuid, String)]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir une personne".to_string()))
        .chain(l.iter().map(|(u, n)| (u.to_string(), n.clone())))
        .collect()
}

pub(crate) fn nom_de(l: &[(Uuid, String)], id: Uuid) -> String {
    l.iter()
        .find(|(u, _)| *u == id)
        .map_or_else(|| "Personne non listée".to_string(), |(_, n)| n.clone())
}

// ── Sujets ─────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn SujetsEpreuve(epreuve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let sujets = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_sujets(epreuve).await }
    });
    let geler = RwSignal::new(false);
    view! {
        <section aria-labelledby="exa-sujets">
            <h2 id="exa-sujets" class="vs-section-titre">"Sujets"</h2>
            <p class="texte-attenue">"Seuls la gestion et les auteurs désignés voient les sujets. Chaque ouverture est inscrite au journal."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match sujets.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des sujets…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sujets.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun sujet déposé"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|s| view! { <LigneSujet s=s ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <DepotSujet epreuve=epreuve ecriture=ecriture/>
            {move || moteur.get().a("examens.session_gerer").then(|| view! {
                <div class="exa-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geler.set(true))>"Geler les sujets validés"</Bouton>
                </div>
                <Confirmation ouvert=geler id="exa-suj-geler" titre="Geler les sujets validés ?"
                    message="Un sujet gelé ne change plus." libelle_confirmer="Geler"
                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        let n = session_web::client().examens_sujets_geler(epreuve).await?;
                        Ok(format!("{n} sujet(s) gelé(s)."))
                    }))/>
                <LotImpression epreuve=epreuve/>
                <Auteurs epreuve=epreuve ecriture=ecriture/>
                <Journal epreuve=epreuve/>
            })}
        </section>
    }
}

#[component]
fn LigneSujet(s: SujetExamen, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = s.id;
    let compromettre = RwSignal::new(false);
    let etat = s.etat.clone();
    let compromis = etat == "compromis";
    let publie = s.publie_le.is_some();
    let au_banque = s.banque_le.is_some();
    let publiable = matches!(etat.as_str(), "valide" | "gele");
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{format!("{}, version {}", libelle_variante(&s.variante), s.version)}</h3>
            <Badge libelle=libelle_etat_sujet(&etat) ton=if compromis { TonEtat::Mal } else { TonEtat::Neutre }/>
            {s.gel_a_faire.then(|| view! { <Badge libelle="À geler" ton=TonEtat::Avertissement/> })}
            <p class="texte-attenue">{format!("Déposé le {}", date_heure_paris(s.depose_le))}</p>
            {s.publie_le.map(|d| view! { <p>{format!("Publié aux élèves le {}", date_heure_paris(d))}</p> })}
            {s.banque_le.map(|d| view! { <p>{format!("Dans la banque de sujets depuis le {}", date_heure_paris(d))}</p> })}
            <div class="exa-actions">
                {publiable.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session_web::client().examens_sujet_publication(id, !publie).await?;
                            Ok(if publie { "Publication retirée." } else { "Publié aux élèves et à leurs responsables." }.to_string())
                        }))>{if publie { "Retirer la publication" } else { "Publier aux élèves (après l'épreuve)" }}</Bouton>
                })}
                {(publiable || au_banque).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session_web::client().examens_sujet_banque(id, !au_banque).await?;
                            Ok(if au_banque { "Retiré de la banque de sujets." } else { "Versé à la banque de sujets : les professeurs le voient cinq ans." }.to_string())
                        }))>{if au_banque { "Retirer de la banque" } else { "Verser à la banque de sujets (après l'épreuve)" }}</Bouton>
                })}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let c = session_web::client();
                        let url = c.examens_sujet_lien(id).await?;
                        ouvrir_adresse(&c.adresse_signee(&url)).map_err(ent_web_api::ApiError::Conflit)?;
                        Ok("Téléchargement lancé et inscrit au journal.".to_string())
                    }))>"Télécharger (journalisé)"</Bouton>
                {(etat == "depose").then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session_web::client().examens_sujet_valider(id).await?;
                            Ok("Sujet validé.".to_string())
                        }))>"Valider"</Bouton>
                })}
                {move || (moteur.get().a("examens.session_gerer") && !compromis).then(|| view! {
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| compromettre.set(true))>"Déclarer compromis"</Bouton>
                })}
            </div>
            <Confirmation ouvert=compromettre id=format!("exa-suj-comp-{id}") titre="Déclarer ce sujet compromis ?"
                message="C'est définitif : ce sujet ne servira plus." libelle_confirmer="Déclarer compromis" danger=true
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    let secours = session_web::client().examens_sujet_compromettre(id).await?;
                    Ok(if secours {
                        "Sujet compromis. Une variante de secours validée peut le remplacer.".to_string()
                    } else {
                        "Sujet compromis. Aucune variante de secours validée : préparez-en une.".to_string()
                    })
                }))/>
        </li>
    }
}

#[component]
fn DepotSujet(epreuve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let variante = RwSignal::new(VARIANTES[0].0.to_string());
    let erreur = RwSignal::new(None::<String>);
    let champ: NodeRef<Input> = NodeRef::new();
    let options: Vec<(String, String)> = VARIANTES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(input) = champ.get_untracked() else {
            return;
        };
        let v = variante.get_untracked();
        erreur.set(None);
        leptos::task::spawn_local(async move {
            let f = match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => f,
                Lecture::Refuse(m) => return erreur.set(Some(m)),
                Lecture::Aucun => return erreur.set(Some("Choisissez le PDF à déposer.".into())),
            };
            use base64::Engine;
            let contenu = base64::engine::general_purpose::STANDARD.encode(&f.octets);
            ecriture.lancer(async move {
                session_web::client()
                    .examens_sujet_deposer_fichier(epreuve, &v, &f.nom, &contenu)
                    .await?;
                input.set_value("");
                Ok("Version déposée.".to_string())
            });
        });
    };
    view! {
        <details>
            <summary>"Déposer une version"</summary>
            <p class="texte-attenue">"Un PDF. Une nouvelle version d'une variante ne remplace pas les précédentes et doit être validée."</p>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="exa-suj-var" libelle="Variante" valeur=variante options=options requis=true/>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="exa-suj-fichier">"Fichier (PDF)"</label>
                    <input id="exa-suj-fichier" class="ui-champ__controle" type="file" accept=".pdf,application/pdf" node_ref=champ/>
                </div>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Déposer"</Bouton>
            </form>
        </details>
    }
}

#[component]
fn LotImpression(epreuve: Uuid) -> impl IntoView {
    let lot = LocalResource::new(move || async move {
        let c = session_web::client();
        let l = c.examens_lot_impression(epreuve).await?;
        let salles: HashMap<Uuid, String> = c
            .examens_salles(epreuve)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|s| (s.id, s.libelle))
            .collect();
        Ok::<_, ent_web_api::ApiError>((l, salles))
    });
    view! {
        <details>
            <summary>"Lot d'impression"</summary>
            {move || match lot.get() {
                None => view! { <Squelette lignes=2 libelle="Calcul du lot…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lot.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <p class="texte-attenue">"Placez les candidats pour calculer les exemplaires."</p> }.into_any(),
                Some(Ok((l, salles))) => view! {
                    <ul>{l.into_iter().map(|x| {
                        let salle = salles.get(&x.salle_epreuve_id).cloned().unwrap_or_else(|| "Salle".into());
                        view! { <li>{format!("{salle} : {} exemplaire(s), {}", x.exemplaires, libelle_variante(&x.variante))}</li> }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Auteurs(epreuve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let agents = LocalResource::new(personnel);
    let choisi = RwSignal::new(String::new());
    let agir = move |retirer: bool| {
        let Ok(u) = Uuid::parse_str(&choisi.get_untracked()) else {
            return ecriture.erreur.set(Some("Choisissez une personne.".into()));
        };
        ecriture.lancer(async move {
            session_web::client()
                .examens_sujet_auteur(epreuve, u, retirer)
                .await?;
            Ok(if retirer {
                "Auteur retiré.".to_string()
            } else {
                "Auteur désigné.".to_string()
            })
        });
    };
    view! {
        <details>
            <summary>"Auteurs désignés"</summary>
            {move || agents.get().map(|a| view! {
                <Selection id="exa-suj-auteur" libelle="Personne" valeur=choisi options=options_personnel(&a)/>
            })}
            <div class="exa-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| agir(false))>"Désigner auteur"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| agir(true))>"Retirer"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Journal(epreuve: Uuid) -> impl IntoView {
    let journal = LocalResource::new(move || async move {
        let l = session_web::client()
            .examens_sujets_journal(epreuve)
            .await?;
        Ok::<_, ent_web_api::ApiError>((l, personnel().await))
    });
    view! {
        <details>
            <summary>"Journal des accès"</summary>
            {move || match journal.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun accès."</p> }.into_any(),
                Some(Ok((l, noms))) => view! {
                    <ul>{l.into_iter().map(|a: AccesSujet| view! {
                        <li>{format!("{} : {} de la version {} ({}) par {}", date_heure_paris(a.acces_le),
                            if a.nature == "telechargement" { "téléchargement" } else { "ouverture" },
                            a.version, libelle_variante(&a.variante), nom_de(&noms, a.user_id))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </details>
    }
}

// ── Copies ─────────────────────────────────────────────────────────────────────────────────────

/// « 20 » ou « 17,5 » en millièmes de point ; au centième près, de 0,01 à 1000.
fn bareme_millimes(t: &str) -> Option<i64> {
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    let m = (v * 100.0).round();
    ((1.0..=100_000.0).contains(&m)).then(|| m as i64 * 10)
}

fn libelle_etat_copie(code: &str) -> &'static str {
    match code {
        "ouverte" => "À répartir",
        "repartie" => "À corriger",
        "corrigee" => "Corrigée",
        "perdue" => "Perdue",
        _ => "État inconnu",
    }
}

fn designation(c: &CopieExamen, noms: &HashMap<Uuid, String>) -> String {
    match (&c.eleve_id, &c.numero_anonyme) {
        (Some(e), _) if noms.contains_key(e) => noms[e].clone(),
        (_, Some(n)) => format!("Copie {n}"),
        _ => "Copie".to_string(),
    }
}

#[component]
pub fn CopiesEpreuve(epreuve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session_web::client();
            let copies = c.examens_copies(epreuve).await?;
            let comptage = c.examens_copies_comptage(epreuve).await?;
            let ids: Vec<Uuid> = copies.iter().filter_map(|x| x.eleve_id).collect();
            let noms: HashMap<Uuid, String> = if ids.is_empty() {
                HashMap::new()
            } else {
                c.messagerie_libelles_eleves(&ids)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|e| (e.id, e.label))
                    .collect()
            };
            Ok::<_, ent_web_api::ApiError>((copies, comptage, noms, personnel().await))
        }
    });
    let choisis: RwSignal<Vec<Uuid>> = RwSignal::new(Vec::new());
    let lever = RwSignal::new(false);
    let bareme = RwSignal::new("20".to_string());
    let repartir = move |_| {
        let c = choisis.get_untracked();
        if c.is_empty() {
            return ecriture
                .erreur
                .set(Some("Cochez au moins un correcteur.".into()));
        }
        ecriture.lancer(async move {
            let n = session_web::client()
                .examens_copies_repartir(epreuve, &c)
                .await?;
            Ok(if n == 0 {
                "Aucune copie répartie : tout l'est déjà, ou les règles d'examen interdisent ces correcteurs (leurs propres élèves).".to_string()
            } else {
                format!("{n} copie(s) réparties.")
            })
        });
    };
    view! {
        <section aria-labelledby="exa-copies">
            <h2 id="exa-copies" class="vs-section-titre">"Copies"</h2>
            <p class="texte-attenue">"Aucune note n'est saisie ici : les notes se saisissent dans les évaluations. L'identité reste cachée tant que l'anonymat n'est pas levé."</p>
            <RetourEcriture ecriture=ecriture/>
            <div class="exa-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let n = session_web::client().examens_copies_ouvrir(epreuve).await?;
                        Ok(format!("{n} copie(s) ouverte(s) d'après l'émargement."))
                    }))>"Ouvrir les copies rendues"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lever.set(true))>"Lever l'anonymat"</Bouton>
            </div>
            <ChampTexte id="exa-cop-bareme" libelle="Barème des évaluations" valeur=bareme/>
            <div class="exa-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        let Some(b) = bareme_millimes(&bareme.get_untracked()) else {
                            ecriture.erreur.set(Some("Barème attendu entre 0,01 et 1000.".to_string()));
                            return;
                        };
                        ecriture.lancer(async move {
                            let (n, sans) = session_web::client().examens_evaluations_creer(epreuve, b).await?;
                            let reste = if sans > 0 { format!(", {sans} candidat(s) sans cours de la matière à noter à part") } else { String::new() };
                            Ok(format!("{n} évaluation(s) créée(s) dans les notes{reste}."))
                        });
                    })>"Créer les évaluations de l'épreuve"</Bouton>
            </div>
            <Confirmation ouvert=lever id="exa-cop-lever" titre="Lever l'anonymat ?"
                message="C'est possible une seule fois, quand toutes les copies non perdues sont corrigées." libelle_confirmer="Lever l'anonymat"
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session_web::client().examens_anonymat_lever(epreuve).await?;
                    Ok("Anonymat levé.".to_string())
                }))/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des copies…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((copies, comptage, noms, agents))) => {
                    let ecart = comptage.iter().filter(|c| c.copies != c.presents).count();
                    let vide = copies.is_empty();
                    view! {
                        {(ecart > 0).then(|| view! { <Alerte niveau=Niveau::Avertissement titre=format!("{ecart} salle(s) où les copies ouvertes ne correspondent pas aux présents.")/> })}
                        {vide.then(|| view! { <EtatVide titre="Aucune copie" message="Les copies s'ouvrent d'après les « copie rendue » de l'émargement."/> })}
                        <fieldset>
                            <legend>"Correcteurs"</legend>
                            {agents.iter().map(|(u, n)| {
                                let (u, n) = (*u, n.clone());
                                let coche = RwSignal::new(choisis.get_untracked().contains(&u));
                                Effect::new(move |_| {
                                    let c = coche.get();
                                    choisis.update(|l| {
                                        l.retain(|x| *x != u);
                                        if c { l.push(u) }
                                    });
                                });
                                view! { <Case id=format!("exa-cor-{u}") libelle=n coche=coche/> }
                            }).collect_view()}
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(repartir)>"Répartir les copies"</Bouton>
                        </fieldset>
                        <ul class="jvs-liste">
                            {copies.into_iter().map(|c| {
                                let nom = designation(&c, &noms);
                                view! { <LigneCopie c=c nom=nom agents=agents.clone() ecriture=ecriture/> }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn LigneCopie(
    c: CopieExamen,
    nom: String,
    agents: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = c.id;
    let perdre = RwSignal::new(false);
    let nouveau = RwSignal::new(String::new());
    let correcteur = c
        .correcteur_id
        .map(|u| nom_de(&agents, u))
        .unwrap_or_else(|| "Aucun correcteur".into());
    let modifiable = c.etat != "corrigee" && c.etat != "perdue";
    let options = options_personnel(&agents);
    view! {
        <li class="jvs-ligne exa-ligne">
            <h3 class="exa-ligne__titre">{nom}</h3>
            <Badge libelle=libelle_etat_copie(&c.etat) ton=TonEtat::Neutre/>
            <p class="texte-attenue">{correcteur}</p>
            {modifiable.then(|| view! {
                <details>
                    <summary>"Corriger la répartition"</summary>
                    <Selection id=format!("exa-cop-{id}") libelle="Nouveau correcteur" valeur=nouveau options=options/>
                    <div class="exa-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let Ok(u) = Uuid::parse_str(&nouveau.get_untracked()) else {
                                return ecriture.erreur.set(Some("Choisissez une personne.".into()));
                            };
                            ecriture.lancer(async move {
                                session_web::client().examens_copie_reaffecter(id, u).await?;
                                Ok("Copie réaffectée.".to_string())
                            });
                        })>"Réaffecter"</Bouton>
                        <Bouton variante=Variante::Danger on_click=Callback::new(move |_| perdre.set(true))>"Déclarer perdue"</Bouton>
                    </div>
                </details>
                <Confirmation ouvert=perdre id=format!("exa-perdue-{id}") titre="Déclarer cette copie perdue ?"
                    message="C'est définitif et tracé." libelle_confirmer="Déclarer perdue" danger=true
                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                        session_web::client().examens_copie_perdue(id).await?;
                        Ok("Copie déclarée perdue.".to_string())
                    }))/>
            })}
        </li>
    }
}

// ── Correcteur ─────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PageMesCopies() -> impl IntoView {
    view! {
        <Title text="Mes copies"/>
        <GardeExamens titre="Mes copies" sous_titre="Les copies d'examen qui vous sont confiées.">
            <ContenuMesCopies/>
        </GardeExamens>
    }
}

#[component]
fn ContenuMesCopies() -> impl IntoView {
    let epreuves =
        LocalResource::new(|| async { session_web::client().examens_mes_copies_epreuves().await });
    view! {
        {move || match epreuves.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| epreuves.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune copie" message="Aucune copie d'examen ne vous est confiée."/> }.into_any(),
            Some(Ok(l)) => view! { {l.into_iter().map(|e| view! { <MonEpreuve e=e/> }).collect_view()} }.into_any(),
        }}
    }
}

#[component]
fn MonEpreuve(e: MesCopiesEpreuve) -> impl IntoView {
    let id = e.epreuve_id;
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let copies = LocalResource::new(move || {
        let _ = version.get();
        async move { session_web::client().examens_mes_copies(id).await }
    });
    view! {
        <section aria-labelledby=format!("exa-mc-{id}")>
            <h2 id=format!("exa-mc-{id}") class="vs-section-titre">{e.libelle.clone()}</h2>
            <p class="texte-attenue">{format!("{} à corriger, {} corrigée(s).", e.a_corriger, e.corrigees)}</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match copies.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des copies…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| copies.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|c| {
                            let cid = c.id;
                            let nom = designation(&c, &HashMap::new());
                            view! {
                                <li class="jvs-ligne">
                                    <span>{nom.clone()}</span>
                                    <Badge libelle=libelle_etat_copie(&c.etat) ton=TonEtat::Neutre/>
                                    {(c.etat == "repartie").then(|| view! {
                                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("{nom} : corrigée") en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session_web::client().examens_copie_corrigee(cid).await?;
                                                Ok("Copie marquée corrigée.".to_string())
                                            }))>"Corrigée"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_empreinte_est_un_sha256_en_minuscules() {
        assert!(empreinte_valide(&"a1".repeat(32)));
        assert!(!empreinte_valide("abc"));
        assert!(!empreinte_valide(&"A1".repeat(32)));
    }

    #[test]
    fn une_copie_se_designe_par_son_numero_tant_que_l_anonymat_tient() {
        let c = CopieExamen {
            id: Uuid::from_u128(1),
            numero_anonyme: Some("123456".into()),
            eleve_id: None,
            etat: "repartie".into(),
            correcteur_id: None,
        };
        assert_eq!(designation(&c, &HashMap::new()), "Copie 123456");
    }
}
