//! Règles de l'établissement (socle 31) : `/web/automatismes/regles`. Partir d'un modèle, voir ce que la règle aurait
//! fait, la faire valider par une autre personne, la suspendre, mettre un élève à part. Aucune règle par défaut.

use ent_types::regles::*;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

pub fn libelle_etat(e: &str) -> &'static str {
    match e {
        "active" => "Active",
        "suspendue" => "Suspendue",
        _ => "À valider",
    }
}

const MOTIFS: [(&str, &str); 5] = [
    ("deuil", "Deuil"),
    ("evenement_grave", "Événement grave"),
    ("greve", "Grève"),
    ("fermeture", "Fermeture"),
    ("autre", "Autre"),
];

fn libelle_motif(m: &str) -> &'static str {
    MOTIFS.iter().find(|x| x.0 == m).map_or("Autre", |x| x.1)
}

#[component]
pub fn PageRegles() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Règles"/>
        <EnTetePage
            surtitre="Automatismes".to_string()
            titre="Les règles de l'établissement".to_string()
            sous_titre="Une règle crée des tâches pour le personnel, et rien d'autre. Elle ne tourne qu'après validation par une seconde personne.".to_string()
        />
        <p><a href="/web/automatismes">"Voir tout ce que ScolIA fait automatiquement"</a></p>
        <p><a href="/web/automatismes/controles">"Contrôles de cohérence et vigilance"</a></p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel || !moteur.get().a("automatismes.lire") => {
                view! { <AccesRefuse message="Cette page est réservée à l'administration et à la direction."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps/> }.into_any(),
        }}
    }
}

#[component]
fn Corps() -> impl IntoView {
    let page = LocalResource::new(|| async { session::client().regles().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| page.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match page.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des règles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Contenu p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(p: PageReglesDto, ecriture: Ecriture) -> impl IntoView {
    let (valider, creer) = (p.peut_valider, p.peut_creer);
    let vide = p.regles.is_empty();
    view! {
        {valider.then(|| view! { <GelRentree ecriture=ecriture/> })}
        {(valider && (!vide || p.gel.is_some())).then(|| view! { <Gel gel=p.gel.clone() ecriture=ecriture/> })}
        {valider.then(|| view! { <Retenus retenus=p.retenus suspendu=p.gel.is_some() ecriture=ecriture/> })}
        {vide.then(|| view! { <EtatVide titre="Aucune règle" message="Rien n'est automatisé par des règles dans cet établissement."/> })}
        <ul class="per-liste">
            {p.regles.into_iter().map(|r| view! { <Carte r=r valider=valider creer=creer ecriture=ecriture/> }).collect_view()}
        </ul>
        <Bilan/>
        {creer.then(|| view! {
            <h2>"Partir d'un modèle"</h2>
            <ul class="per-liste">
                {p.recettes.clone().into_iter().map(|r| view! { <Modele r=r recettes=p.recettes.clone() niveaux=p.niveaux.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
        })}
    }
}

fn mois_court(m: &str) -> String {
    m.split_once('-')
        .map_or_else(|| m.to_string(), |(a, m)| format!("{m}/{a}"))
}

/// Douze mois de comptes par règle (AU10) : ce qu'elle a produit, ce qui a été traité, les retours. Aucun nom : le tableau
/// peut être présenté en instance. Chargé à la demande.
#[component]
fn Bilan() -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let donnees = LocalResource::new(move || async move {
        if ouvert.get() {
            Some(session::client().regles_bilan().await)
        } else {
            None
        }
    });
    view! {
        <h2>"Bilan sur douze mois"</h2>
        <p><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            {move || if ouvert.get() { "Masquer le bilan" } else { "Voir le bilan" }}
        </Bouton></p>
        {move || match donnees.get().flatten() {
            None => ouvert.get().then(|| view! { <Squelette lignes=3 libelle="Chargement du bilan…"/> }.into_any()),
            Some(Err(e)) => Some(view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any()),
            Some(Ok(_)) if !ouvert.get() => None,
            Some(Ok(b)) => Some(view! {
                <p class="texte-attenue">{format!("Le détail par élève est effacé après {} jours ; les comptes par mois restent.", b.journal_jours)}</p>
                {b.regles.is_empty().then(|| view! { <p class="texte-attenue">"Aucune règle n'a encore agi."</p> })}
                {b.regles.into_iter().map(|r| view! {
                    <h3>{r.titre.clone()}{r.archivee.then_some(" (archivée)")}</h3>
                    {r.a_revoir.then(|| view! { <p><Badge ton=TonEtat::Avertissement libelle="À revoir : moins d'une tâche sur dix est traitée"/></p> })}
                    <table class="ui-tableau">
                        <caption class="ui-sr">{format!("Bilan mensuel de la règle {}", r.titre)}</caption>
                        <thead><tr>
                            <th scope="col">"Mois"</th><th scope="col">"Tâches créées"</th><th scope="col">"Traitées"</th>
                            <th scope="col">"Jugées inutiles"</th><th scope="col">"Révisions demandées"</th>
                        </tr></thead>
                        <tbody>
                            {r.mois.into_iter().map(|m| view! {
                                <tr>
                                    <th scope="row">{mois_court(&m.mois)}</th><td>{m.effets}</td><td>{m.faites}</td>
                                    <td>{m.non_pertinentes}</td><td>{m.revisions}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }).collect_view()}
            }.into_any()),
        }}
    }
}

/// Suspension de toutes les règles (et levée).
#[component]
fn Gel(gel: Option<GelReglesDto>, ecriture: Ecriture) -> impl IntoView {
    if let Some(g) = gel {
        return view! {
            <div class="per-carte">
                <p><strong>{format!("Toutes les règles sont suspendues jusqu'au {} ({}).", g.jusqu_au.format("%d/%m/%Y"), libelle_motif(&g.motif).to_lowercase())}</strong></p>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async {
                    session::client().regles_geler(None).await?;
                    Ok("Les règles reprennent.".to_string())
                }))>"Reprendre les règles"</Bouton>
            </div>
        }
        .into_any();
    }
    let motif = RwSignal::new("evenement_grave".to_string());
    let jours = RwSignal::new("7".to_string());
    let relances = RwSignal::new(true);
    let rappels = RwSignal::new(true);
    let resumes = RwSignal::new(true);
    view! {
        <details class="per-carte">
            <summary>"Suspendre toutes les règles"</summary>
            <p class="texte-attenue">
                "La sécurité des élèves, les codes de connexion et les messages écrits par une personne partent toujours. Cochez les envois automatiques à retenir."
            </p>
            <Case id="gel-relances" libelle="Relances" coche=relances/>
            <Case id="gel-rappels" libelle="Rappels" coche=rappels/>
            <Case id="gel-resumes" libelle="Résumés" coche=resumes/>
            <Selection id="gel-motif" libelle="Motif" valeur=motif options=MOTIFS.iter().map(|m| (m.0.to_string(), m.1.to_string())).collect()/>
            <ChampTexte id="gel-jours" libelle="Nombre de jours (14 au plus)" valeur=jours genre="number"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let m = motif.get_untracked();
                let j = jours.get_untracked().trim().parse::<u16>().unwrap_or(0);
                let f = [relances.get_untracked(), rappels.get_untracked(), resumes.get_untracked()];
                ecriture.lancer(async move {
                    session::client().regles_geler(Some((&m, j, f))).await?;
                    Ok("Toutes les règles sont suspendues.".to_string())
                });
            })>"Suspendre toutes les règles"</Bouton>
        </details>
    }
    .into_any()
}

/// AU5 : à la rentrée, les règles d'assiduité attendent que les listes soient stables.
#[component]
fn GelRentree(ecriture: Ecriture) -> impl IntoView {
    let actuel = LocalResource::new(|| async { session::client().regles_gel_rentree().await });
    view! {
        {move || actuel.get().and_then(Result::ok).map(|j| {
            let jours = RwSignal::new(j.to_string());
            let enregistrer = Callback::new(move |_| {
                let n = jours.get_untracked().trim().parse::<i64>().unwrap_or(-1);
                ecriture.lancer(async move {
                    session::client().regles_regler_gel_rentree(n).await?;
                    Ok("Réglage enregistré.".to_string())
                });
            });
            view! {
                <details class="per-carte">
                    <summary>"Semaine de rentrée"</summary>
                    <ChampTexte id="gel-rentree-jours" libelle="Jours sans règles d'assiduité à la rentrée (0 pour aucun)" valeur=jours genre="number"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                </details>
            }
        })}
    }
}

/// Envois retenus par la suspension : à libérer une fois levée, ou à abandonner.
#[component]
fn Retenus(retenus: EnvoisRetenusDto, suspendu: bool, ecriture: Ecriture) -> impl IntoView {
    let total = retenus.relances + retenus.rappels + retenus.resumes;
    (total > 0).then(|| view! {
        <div class="per-carte">
            <p><strong>{format!("Envois retenus : {total}")}</strong></p>
            <p>{format!("Relances : {} · rappels : {} · résumés : {}", retenus.relances, retenus.rappels, retenus.resumes)}</p>
            {(!suspendu).then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async {
                    session::client().regles_envois_retenus(true).await?;
                    Ok("Les envois repartent au prochain passage.".to_string())
                }))>"Les envoyer"</Bouton>
            })}
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async {
                session::client().regles_envois_retenus(false).await?;
                Ok("Envois abandonnés.".to_string())
            }))>"Les abandonner"</Bouton>
        </div>
    })
}

#[component]
fn Modele(
    r: RecetteRegleDto,
    recettes: Vec<RecetteRegleDto>,
    niveaux: Vec<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let code = r.code.clone();
    let seuil = RwSignal::new(r.seuil_defaut.to_string());
    let jours = RwSignal::new(r.jours_defaut.to_string());
    let niveau = RwSignal::new(String::new());
    let effet = RwSignal::new("tache".to_string());
    let titre_libre = RwSignal::new(String::new());
    let autre = RwSignal::new(String::new());
    let autre_seuil = RwSignal::new("1".to_string());
    let autre_jours = RwSignal::new("14".to_string());
    let autres: Vec<(String, String)> = std::iter::once((String::new(), "Aucune".to_string()))
        .chain(
            recettes
                .iter()
                .filter(|x| x.code != r.code)
                .map(|x| (x.code.clone(), x.titre.clone())),
        )
        .collect();
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Tout l'établissement".to_string()))
            .chain(niveaux.into_iter().map(|n| (n.clone(), n)))
            .collect();
    view! {
        <li class="per-carte">
            <strong>{r.titre.clone()}</strong>
            <p>{r.description.clone()}</p>
            <ChampTexte id=format!("seuil-{code}") libelle="À partir de (nombre de fois)" valeur=seuil genre="number"/>
            <ChampTexte id=format!("jours-{code}") libelle="Sur les derniers jours" valeur=jours genre="number"/>
            <Selection id=format!("niveau-{code}") libelle="Élèves concernés" valeur=niveau options=options/>
            <details>
                <summary>"Plus de réglages"</summary>
                <Selection id=format!("effet-{code}") libelle="Que faire" valeur=effet options=vec![
                    ("tache".to_string(), "Créer une tâche pour la direction".to_string()),
                    ("information".to_string(), "Seulement informer la direction".to_string()),
                ]/>
                <ChampTexte id=format!("titre-{code}") libelle="Intitulé (vide : celui du modèle)" valeur=titre_libre/>
                <Selection id=format!("autre-{code}") libelle="Et aussi, en même temps" valeur=autre options=autres/>
                {
                    let code = code.clone();
                    move || (!autre.get().is_empty()).then(|| view! {
                        <ChampTexte id=format!("autre-seuil-{code}") libelle="À partir de (nombre de fois)" valeur=autre_seuil genre="number"/>
                        <ChampTexte id=format!("autre-jours-{code}") libelle="Sur les derniers jours" valeur=autre_jours genre="number"/>
                    })
                }
            </details>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=format!("Préparer la règle : {}", r.titre) on_click=Callback::new(move |_| {
                let b = NouvelleRegleBody {
                    recette: code.clone(),
                    seuil: seuil.get_untracked().trim().parse().unwrap_or(0),
                    jours: jours.get_untracked().trim().parse().unwrap_or(0),
                    niveau: Some(niveau.get_untracked()).filter(|n| !n.is_empty()),
                    effet: Some(effet.get_untracked()),
                    titre: Some(titre_libre.get_untracked()).filter(|t| !t.trim().is_empty()),
                    et_aussi: Some(autre.get_untracked()).filter(|a| !a.is_empty()).map(|recette| ConditionCombinee {
                        recette,
                        seuil: autre_seuil.get_untracked().trim().parse().unwrap_or(0),
                        jours: autre_jours.get_untracked().trim().parse().unwrap_or(0),
                    }),
                };
                ecriture.lancer(async move {
                    session::client().regle_creer(&b).await?;
                    Ok("Règle préparée. Elle ne fait rien tant qu'elle n'est pas validée.".to_string())
                });
            })>"Préparer la règle"</Bouton>
        </li>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Volet {
    Ferme,
    Simulation,
    Journal,
}

#[component]
fn Carte(r: RegleDto, valider: bool, creer: bool, ecriture: Ecriture) -> impl IntoView {
    let (id, version) = (r.id, r.version_id);
    let volet = RwSignal::new(Volet::Ferme);
    let basculer = move |v: Volet| volet.update(|x| *x = if *x == v { Volet::Ferme } else { v });
    let action = move |a: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client().regle_version_action(version, a).await?;
            Ok(message.to_string())
        });
    };
    let ton = match r.etat.as_str() {
        "active" => TonEtat::Ok,
        "suspendue" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    };
    let etat = r.etat.clone();
    let titre = r.titre.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{r.titre.clone()}</strong>
                <Badge libelle=libelle_etat(&r.etat).to_string() ton=ton/>
            </div>
            <p>{r.phrase.clone()}</p>
            {(etat != "brouillon").then(|| view! { <p class="texte-attenue">{format!("Sur 30 jours : {} tâche(s) créée(s), {} traitée(s).", r.effets_30_jours, r.faites_30_jours)}</p> })}
            {(etat == "brouillon" && r.redigee_par_moi).then(|| view! { <p class="texte-attenue">"Vous l'avez préparée : une autre personne habilitée doit la valider."</p> })}
            <div class="per-carte__actions">
                {(valider || creer).then(|| view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| basculer(Volet::Simulation))>"Voir ce qu'elle aurait fait"</Bouton>
                })}
                {(valider && etat == "brouillon" && !r.redigee_par_moi).then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| action("valider", "Règle validée et active."))>"Valider et activer"</Bouton>
                })}
                {(valider && etat == "active").then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| action("suspendre", "Règle suspendue."))>"Suspendre"</Bouton>
                })}
                {(valider && etat == "suspendue").then(|| view! {
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| action("reprendre", "Règle reprise."))>"Reprendre"</Bouton>
                })}
                {(valider && etat != "brouillon").then(|| view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| basculer(Volet::Journal))>"Journal et élèves mis à part"</Bouton>
                })}
                {creer.then(|| view! {
                    <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer la règle : {titre}") en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().regle_retirer(id).await?;
                        Ok("Règle retirée.".to_string())
                    }))>"Retirer"</Bouton>
                })}
            </div>
            {move || match volet.get() {
                Volet::Ferme => ().into_any(),
                Volet::Simulation => view! { <Simulation regle=id version=version peut_ecarter=valider ecriture=ecriture/> }.into_any(),
                Volet::Journal => view! { <Journal regle=id ecriture=ecriture/> }.into_any(),
            }}
        </li>
    }
}

/// Bouton « ne plus appliquer à cet élève » (correction à la main).
#[component]
fn Ecarter(regle: Uuid, eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    view! {
        <Bouton variante=Variante::Discret libelle_accessible=format!("Ne plus appliquer la règle à {nom}") en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
            session::client().regle_exclure(regle, eleve).await?;
            Ok("Élève mis à part de la règle.".to_string())
        }))>"Mettre à part"</Bouton>
    }
}

#[component]
fn Simulation(regle: Uuid, version: Uuid, peut_ecarter: bool, ecriture: Ecriture) -> impl IntoView {
    let sim =
        LocalResource::new(move || async move { session::client().regle_simuler(version).await });
    move || {
        match sim.get() {
        None => view! { <Squelette lignes=3 libelle="Calcul sur les quatre dernières semaines…"/> }.into_any(),
        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sim.refetch())/> }.into_any(),
        Some(Ok(s)) => view! {
            <div>
                <p>{format!("Sur les {} derniers jours, la règle aurait créé {} tâche(s) pour {} élève(s), {} au plus le même jour. Rien n'a été écrit.", s.jours, s.taches, s.eleves.len(), s.pic_par_jour)}</p>
                {s.avertissements.iter().map(|a| view! { <p class="per-refus">{a.clone()}</p> }).collect_view()}
                <ul>
                    {s.eleves.into_iter().take(50).map(|e| view! {
                        <li>
                            {format!("{} : {} fois ", e.nom, e.fois)}
                            {peut_ecarter.then(|| view! { <Ecarter regle=regle eleve=e.eleve_id nom=e.nom.clone() ecriture=ecriture/> })}
                        </li>
                    }).collect_view()}
                </ul>
            </div>
        }.into_any(),
    }
    }
}

#[component]
fn Journal(regle: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>((
            c.regle_journal(regle).await?,
            c.regle_exclusions(regle).await?,
        ))
    });
    move || {
        match donnees.get() {
        None => view! { <Squelette lignes=3 libelle="Chargement du journal…"/> }.into_any(),
        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
        Some(Ok((journal, exclus))) => view! {
            <div>
                <h3>"Ce que la règle a fait"</h3>
                {journal.is_empty().then(|| view! { <p class="texte-attenue">"Rien pour le moment."</p> })}
                <ul>
                    {journal.into_iter().map(|x| view! {
                        <li>
                            {format!("{} · {} · {} ", a_paris(x.le).format("%d/%m/%Y"), x.nom, x.pourquoi)}
                            <Ecarter regle=regle eleve=x.eleve_id nom=x.nom.clone() ecriture=ecriture/>
                        </li>
                    }).collect_view()}
                </ul>
                <h3>"Élèves mis à part"</h3>
                {exclus.is_empty().then(|| view! { <p class="texte-attenue">"Aucun."</p> })}
                <ul>
                    {exclus.into_iter().map(|e| {
                        let eleve = e.eleve_id;
                        view! {
                            <li>
                                {match e.jusqu_au {
                                    Some(j) => format!("{} (jusqu'au {}) ", e.nom, j.format("%d/%m/%Y")),
                                    None => format!("{} ", e.nom),
                                }}
                                <Bouton variante=Variante::Discret libelle_accessible=format!("Appliquer de nouveau la règle à {}", e.nom) en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    session::client().regle_reintegrer(regle, eleve).await?;
                                    Ok("La règle s'applique de nouveau à cet élève.".to_string())
                                }))>"Remettre"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </div>
        }.into_any(),
    }
    }
}
