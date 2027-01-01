//! **Exercices de sûreté** (`/web/surete/exercices`, socle 14, AS11) : planifier, cocher les préalables, lancer,
//! informer les familles, recueillir les constats, noter la transmission. Les droits sont décidés par le serveur.

use chrono::{DateTime, Local, NaiveDate, Utc};
use ent_types::accueil_securite::*;
use ent_web_ui::{
    Bouton, Case, ChampTexte, Confirmation, EnTetePage, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{libelle, ALERTES};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn instant(d: DateTime<Utc>) -> String {
    d.with_timezone(&Local)
        .format("%d/%m/%Y à %H:%M")
        .to_string()
}

fn duree(s: i64) -> String {
    format!("{} min {:02} s", s / 60, s % 60)
}

fn etat_texte(etat: &str) -> &'static str {
    match etat {
        "prevu" => "prévu",
        "en_cours" => "en cours",
        "realise" => "réalisé",
        _ => "annulé",
    }
}

#[component]
pub fn PageExercicesSurete() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().exercices_surete().await }
    });
    view! {
        <Title text="Exercices de sûreté"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Exercices".to_string()
            sous_titre="Un exercice se prépare, se chronomètre et se relit. Une alerte réelle l'arrête toujours.".to_string()
        />
        <p class="fin-rangee">
            <a href="/web/surete">"Mise en sûreté"</a>" · "
            <a href="/web/surete/registre">"Registre et comptes rendus"</a>
        </p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des exercices…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Contenu d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(d: ExercicesDto, ecriture: Ecriture) -> impl IntoView {
    let (prepare, lance) = (d.peut_preparer, d.peut_lancer);
    view! {
        {(!d.compteurs.is_empty()).then(|| view! {
            <section aria-labelledby="exo-compte">
                <h2 id="exo-compte" class="vs-section-titre">"Depuis le 1er septembre"</h2>
                <ul>
                    {d.compteurs.into_iter().map(|c| view! {
                        <li>{format!("{} : {} fait(s) sur {} attendu(s)", libelle(&ALERTES, &c.kind), c.faits, c.attendus)}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {prepare.then(|| view! { <Planifier ecriture=ecriture/> })}
        <section aria-labelledby="exo-liste">
            <h2 id="exo-liste" class="vs-section-titre">"Exercices"</h2>
            {d.exercices.is_empty().then(|| view! { <p>"Aucun exercice à afficher."</p> })}
            {d.exercices.into_iter().map(|x| view! {
                <Fiche x=x prepare=prepare lance=lance ecriture=ecriture/>
            }).collect_view()}
        </section>
    }
}

#[component]
fn Planifier(ecriture: Ecriture) -> impl IntoView {
    let genre = RwSignal::new("incendie".to_string());
    let prevu = RwSignal::new(String::new());
    let scenario = RwSignal::new(String::new());
    let observateurs = RwSignal::new(String::new());
    let envoyer = Callback::new(move |_| {
        let Ok(prevu_le) = NaiveDate::parse_from_str(&prevu.get_untracked(), "%Y-%m-%d") else {
            ecriture.erreur.set(Some("Indiquez la date prévue.".into()));
            return;
        };
        let b = ExerciceSaisieDto {
            kind: genre.get_untracked(),
            scenario: scenario.get_untracked(),
            prevu_le,
            observateurs: observateurs.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().planifier_exercice_surete(&b).await?;
            Ok("Exercice planifié.".to_string())
        });
    });
    view! {
        <section aria-labelledby="exo-planifier">
            <h2 id="exo-planifier" class="vs-section-titre">"Planifier"</h2>
            <div class="fin-rangee">
                <Selection id="exo-kind" libelle="Nature" valeur=genre
                    options={ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <ChampTexte id="exo-date" libelle="Date prévue" valeur=prevu genre="date"/>
            </div>
            <ZoneTexte id="exo-scenario" libelle="Scénario (visible de la direction seulement)" valeur=scenario/>
            <ChampTexte id="exo-observateurs" libelle="Observateurs" valeur=observateurs/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=envoyer>"Planifier l'exercice"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Fiche(x: ExerciceDto, prepare: bool, lance: bool, ecriture: Ecriture) -> impl IntoView {
    let id = x.id;
    let prevu = x.etat == "prevu";
    let lance_ou_fait = matches!(x.etat.as_str(), "en_cours" | "realise");
    let titre = format!(
        "{}, prévu le {} : {}",
        libelle(&ALERTES, &x.kind),
        jour(x.prevu_le),
        etat_texte(&x.etat)
    );
    let ppms = matches!(x.kind.as_str(), "intrusion" | "confinement");
    let p = x.prealables;
    let prets = p.forces_prevenues
        && p.communaute_informee
        && p.eleves_besoins_prepares
        && p.sans_arme_factice;
    let c = x.chronometrage;
    let temps = [
        ("Premier élève pointé à l'abri", c.premier_pointage),
        ("Dernier élève pointé", c.dernier_pointage),
        ("Levée", c.levee),
    ]
    .into_iter()
    .filter_map(|(l, s)| s.map(|s| format!("{l} après {}", duree(s))))
    .collect::<Vec<_>>();
    let confirmer = RwSignal::new(false);
    let lancer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().lancer_exercice_surete(id).await?;
            Ok("Exercice lancé : suivez-le sur la page de mise en sûreté.".to_string())
        })
    });
    view! {
        <article class="fiche-urgence">
            <h3>{titre}</h3>
            {(!x.scenario.is_empty()).then(|| view! { <p class="voy-circulaire">{x.scenario.clone()}</p> })}
            {(!x.observateurs.is_empty()).then(|| view! { <p>{format!("Observateurs : {}", x.observateurs)}</p> })}
            {x.scenario_repete.then(|| view! {
                <p role="status"><strong>"Même scénario que l'exercice précédent : changez-le pour que l'exercice reste utile."</strong></p>
            })}
            {(!temps.is_empty()).then(|| view! { <ul>{temps.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul> })}
            {(prevu && prepare).then(|| view! { <Prealables id=id p=p ppms=ppms ecriture=ecriture/> })}
            {(prevu && lance).then(|| view! {
                {(ppms && !prets).then(|| view! { <p>"Lancement possible une fois les quatre préalables cochés."</p> })}
                <div class="dis-actions">
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>"Lancer l'exercice"</Bouton>
                    {prepare.then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().annuler_exercice_surete(id).await?;
                            Ok("Exercice annulé.".to_string())
                        }))>"Annuler"</Bouton>
                    })}
                </div>
                <Confirmation ouvert=confirmer id=format!("exo-lancer-{id}") titre="Lancer l'exercice ?"
                    message="Les personnels sont prévenus tout de suite qu'un exercice commence."
                    libelle_confirmer="Lancer" danger=true on_confirmer=lancer/>
            })}
            {(prepare && x.etat != "annule").then(|| match x.familles_informees_le {
                Some(le) => view! { <p>{format!("Familles informées le {}.", instant(le))}</p> }.into_any(),
                None => view! {
                    <Texte id=id geste="familles" libelle="Message aux familles" bouton="Envoyer aux familles"
                        confirmation="Toutes les familles recevront ce message. Envoyer ?" fait="Familles informées."
                        ecriture=ecriture/>
                }.into_any(),
            })}
            {lance_ou_fait.then(|| view! {
                <h4>"Retour d'expérience"</h4>
                <ul>
                    {x.constats.iter().map(|c| view! {
                        <li>{format!("{} ({}) : {}", c.auteur_nom, instant(c.le), c.texte)}</li>
                    }).collect_view()}
                </ul>
                <Texte id=id geste="constats" libelle="Ce que vous avez constaté" bouton="Ajouter le constat"
                    confirmation="" fait="Constat ajouté." ecriture=ecriture/>
            })}
            {(prepare && x.etat == "realise").then(|| match (x.transmis_le, x.transmis_a.clone()) {
                (Some(le), Some(a)) => view! { <p>{format!("Transmis à {a} le {}.", instant(le))}</p> }.into_any(),
                _ => view! {
                    <p>"Après validation du compte rendu : imprimez-le depuis le registre, envoyez-le, puis notez-le ici. ScolIA n'envoie rien à la DSDEN."</p>
                    <Texte id=id geste="transmission" libelle="Transmis à (DSDEN, mairie…)" bouton="Noter la transmission"
                        confirmation="" fait="Transmission notée." ecriture=ecriture/>
                }.into_any(),
            })}
        </article>
    }
}

#[component]
fn Prealables(id: uuid::Uuid, p: PrealablesDto, ppms: bool, ecriture: Ecriture) -> impl IntoView {
    let forces = RwSignal::new(p.forces_prevenues);
    let communaute = RwSignal::new(p.communaute_informee);
    let eleves = RwSignal::new(p.eleves_besoins_prepares);
    let arme = RwSignal::new(p.sans_arme_factice);
    let enregistrer = Callback::new(move |_| {
        let p = PrealablesDto {
            forces_prevenues: forces.get_untracked(),
            communaute_informee: communaute.get_untracked(),
            eleves_besoins_prepares: eleves.get_untracked(),
            sans_arme_factice: arme.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .prealables_exercice_surete(id, &p)
                .await?;
            Ok("Préalables enregistrés.".to_string())
        });
    });
    view! {
        <fieldset>
            <legend>{if ppms { "Préalables (obligatoires avant le lancement)" } else { "Préalables" }}</legend>
            <Case id=format!("exo-forces-{id}") libelle="Forces de sécurité prévenues" coche=forces/>
            <Case id=format!("exo-communaute-{id}") libelle="Communauté éducative informée" coche=communaute/>
            <Case id=format!("exo-eleves-{id}") libelle="Élèves à besoins particuliers préparés" coche=eleves/>
            <Case id=format!("exo-arme-{id}") libelle="Aucune arme factice" coche=arme/>
            <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer les préalables"</Bouton>
        </fieldset>
    }
}

/// Un texte puis un geste (familles, constat, transmission). `confirmation` vide : pas de question.
#[component]
fn Texte(
    id: uuid::Uuid,
    geste: &'static str,
    libelle: &'static str,
    bouton: &'static str,
    confirmation: &'static str,
    fait: &'static str,
    ecriture: Ecriture,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let demander = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .texte_exercice_surete(id, geste, &t)
                .await?;
            Ok(fait.to_string())
        });
    });
    view! {
        <ZoneTexte id=format!("exo-{geste}-{id}") libelle=libelle valeur=texte/>
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                if texte.get_untracked().trim().is_empty() {
                    ecriture.erreur.set(Some("Écrivez d'abord le texte.".into()));
                } else if confirmation.is_empty() {
                    envoyer.run(());
                } else {
                    demander.set(true);
                }
            })>{bouton}</Bouton>
        </div>
        <Confirmation ouvert=demander id=format!("exo-conf-{geste}-{id}") titre=bouton
            message=confirmation libelle_confirmer="Envoyer" on_confirmer=envoyer/>
    }
}
