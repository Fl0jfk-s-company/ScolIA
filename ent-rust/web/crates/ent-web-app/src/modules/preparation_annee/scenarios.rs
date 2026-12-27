//! Scénarios et propositions de répartition : créer, remplir, proposer, arbitrer.

use ent_types::personnels_prevision::{
    libelle_code, ArbitrerScenarioBody, CreerScenarioBody, LigneScenarioBody, LigneScenarioDto,
    ModifierScenarioBody, ScenarioDto, ScenarioResumeDto, ScenariosDto, ETATS_SCENARIO,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    intitule, lire_heures, nom_discipline, phrase_arbitrage, phrase_charge, phrase_scenario,
    saisie_heures, ton_scenario,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Scenarios(annee: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move { session::client().scenarios(annee).await });
    let ouvert = RwSignal::new(None::<Uuid>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        {move || match liste.get() {
            // Le refus est déjà dit par les vœux, au-dessus.
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            None => view! { <Squelette lignes=3 libelle="Chargement des scénarios…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Liste annee=annee l=l ouvert=ouvert ecriture=ecriture/> }.into_any(),
        }}
        {move || ouvert.get().map(|id| view! { <Detail id=id ouvert=ouvert version=version ecriture=ecriture/> })}
    }
}

#[component]
fn Liste(
    annee: Uuid,
    l: ScenariosDto,
    ouvert: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let titre = match l.arbitre {
        true => "Scénarios et propositions",
        false => "Mes propositions",
    };
    let arbitre = l.arbitre;
    let copies: Vec<(String, String)> =
        std::iter::once((String::new(), "La répartition actuelle".to_string()))
            .chain(
                l.scenarios
                    .iter()
                    .map(|s| (s.id.to_string(), s.nom.clone())),
            )
            .collect();
    let disciplines = l.mes_disciplines;
    let vide = l.scenarios.is_empty();
    view! {
        <section class="rva-section" aria-labelledby="pra-scenarios">
            <h2 id="pra-scenarios" class="vs-section-titre">{titre}</h2>
            <p class="texte-attenue">"Un scénario ne change rien tant que la direction ne l'a pas retenu."</p>
            <RetourEcriture ecriture=ecriture/>
            <Creer annee=annee disciplines=disciplines copies=copies ouvert=ouvert ecriture=ecriture/>
            {vide.then(|| view! { <EtatVide titre="Aucun scénario" message="Créez un premier brouillon pour comparer des affectations."/> })}
            <ul class="rva-lignes">
                {l.scenarios.into_iter().map(|s| view! { <Resume s=s arbitre=arbitre ouvert=ouvert ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Creer(
    annee: Uuid,
    disciplines: Vec<String>,
    copies: Vec<(String, String)>,
    ouvert: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let copie = RwSignal::new(String::new());
    let discipline = RwSignal::new(disciplines.first().cloned().unwrap_or_default());
    let options: Vec<(String, String)> = disciplines
        .iter()
        .map(|d| (d.clone(), nom_discipline(d)))
        .collect();
    let creer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let b = CreerScenarioBody {
                nom: nom.get_untracked(),
                note: None,
                discipline_code: Some(discipline.get_untracked()).filter(|d| !d.is_empty()),
                copie_de: Uuid::parse_str(&copie.get_untracked()).ok(),
            };
            let s = session::client().scenario_creer(annee, &b).await?;
            ouvert.set(Some(s.id));
            Ok("Brouillon créé : remplissez-le ci-dessous.".to_string())
        });
    });
    view! {
        <details class="vis-ouvrir">
            <summary>"Nouveau brouillon"</summary>
            <div class="vis-formulaire">
                <ChampTexte id="pra-nom" libelle="Nom du brouillon" valeur=nom requis=true/>
                <Selection id="pra-copie" libelle="Partir de" valeur=copie options=copies/>
                {(options.len() > 1).then(|| view! { <Selection id="pra-discipline" libelle="Discipline" valeur=discipline options=options/> })}
            </div>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=creer>"Créer le brouillon"</Bouton>
        </details>
    }
}

#[component]
fn Resume(
    s: ScenarioResumeDto,
    arbitre: bool,
    ouvert: RwSignal<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = s.id;
    let (nom, etat) = (s.nom.clone(), s.etat.clone());
    let proposition = s.discipline_code.is_some();
    let a_arbitrer = arbitre
        && matches!(
            (proposition, etat.as_str()),
            (true, "propose") | (false, "brouillon")
        );
    let modifiable = s.modifiable;
    let confirmer = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let decider = move |retenir: bool| {
        ecriture.lancer(async move {
            let b = ArbitrerScenarioBody {
                retenir,
                motif: Some(motif.get_untracked()),
            };
            let a = session::client().scenario_arbitrer(id, &b).await?;
            Ok(phrase_arbitrage(&a))
        });
    };
    let proposer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().scenario_proposer(id).await?;
            Ok("Proposition envoyée à la direction.".to_string())
        });
    });
    let supprimer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().scenario_supprimer(id).await?;
            ouvert.set(None);
            Ok("Brouillon supprimé.".to_string())
        });
    });
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{nom.clone()}</strong>
                <Badge libelle=libelle_code(ETATS_SCENARIO, &etat) ton=ton_scenario(&etat)/>
                <span class="texte-attenue">{phrase_scenario(&s)}</span>
            </div>
            {s.motif_arbitrage.map(|m| view! { <p>{format!("Réponse de la direction : {m}")}</p> })}
            <div class="rva-ligne__actions">
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Ouvrir {nom}")
                    on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                {(modifiable && proposition).then(|| view! {
                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=proposer>"Proposer à la direction"</Bouton>
                })}
                {a_arbitrer.then(|| view! {
                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| confirmer.set(true))>"Retenir"</Bouton>
                })}
                {modifiable.then(|| view! {
                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=supprimer>"Supprimer"</Bouton>
                })}
            </div>
            {(a_arbitrer && proposition).then(|| view! {
                <div class="vis-formulaire">
                    <ChampTexte id=format!("pra-motif-{id}") libelle="Réponse au coordinateur" valeur=motif/>
                </div>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| decider(false))>"Écarter cette proposition"</Bouton>
            })}
            <ConfirmationDetaillee
                ouvert=confirmer
                id=format!("pra-retenir-{id}")
                titre="Retenir ce scénario"
                message=Signal::derive(|| "Appliquer ces affectations aux services prévus ? Celles d'un scénario retenu auparavant sont remplacées.".to_string())
                libelle_confirmer="Retenir"
                on_confirmer=Callback::new(move |_| decider(true))
            />
        </li>
    }
}

#[component]
fn Detail(
    id: Uuid,
    ouvert: RwSignal<Option<Uuid>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let s = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().scenario(id).await }
    });
    view! {
        <section class="rva-section" aria-labelledby="pra-detail">
            {move || match s.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du scénario…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| s.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Affectations d=d ecriture=ecriture/> }.into_any(),
            }}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(None))>"Fermer"</Bouton>
        </section>
    }
}

#[derive(Clone, Copy)]
struct Choix {
    service: Uuid,
    agent: RwSignal<String>,
    heures: RwSignal<String>,
}

#[component]
fn Affectations(d: ScenarioDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.resume.id;
    let modifiable = d.resume.modifiable;
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Sans titulaire".to_string()))
            .chain(
                d.agents
                    .iter()
                    .map(|a| (a.id.to_string(), a.libelle.clone())),
            )
            .collect();
    let choix: Vec<Choix> = d
        .lignes
        .iter()
        .map(|l| Choix {
            service: l.service_id,
            agent: RwSignal::new(l.agent_id.map(|a| a.to_string()).unwrap_or_default()),
            heures: RwSignal::new(saisie_heures(l.heures_hebdo)),
        })
        .collect();
    let garde = StoredValue::new(choix.clone());
    let enregistrer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let lignes = garde
                .get_value()
                .into_iter()
                .map(|c| {
                    Ok(LigneScenarioBody {
                        service_id: c.service,
                        agent_id: Uuid::parse_str(&c.agent.get_untracked()).ok(),
                        heures_hebdo: lire_heures(&c.heures.get_untracked())
                            .map_err(|m| ApiError::Invalide(m.into()))?,
                    })
                })
                .collect::<Result<Vec<_>, ApiError>>()?;
            session::client()
                .scenario_modifier(id, &ModifierScenarioBody { lignes })
                .await?;
            Ok("Brouillon enregistré.".to_string())
        });
    });
    view! {
        <h3 id="pra-detail">{d.resume.nom.clone()}</h3>
        {(!d.charges.is_empty()).then(|| view! {
            <ul class="rva-constats">
                {d.charges.iter().map(|c| {
                    let (phrase, ton) = phrase_charge(c);
                    view! { <li>{format!("{} : ", c.agent)}<Badge libelle=phrase ton=ton/></li> }
                }).collect_view()}
            </ul>
        })}
        <ul class="rva-lignes">
            {d.lignes.into_iter().zip(choix).map(|(l, c)| view! { <Ligne l=l c=c options=options.clone() modifiable=modifiable/> }).collect_view()}
        </ul>
        {modifiable.then(|| view! {
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer le brouillon"</Bouton>
        })}
    }
}

#[component]
fn Ligne(
    l: LigneScenarioDto,
    c: Choix,
    options: Vec<(String, String)>,
    modifiable: bool,
) -> impl IntoView {
    let titre = intitule(&l);
    let id = l.service_id;
    // Un titulaire qui a quitté la liste (départ, changement de discipline) reste affiché.
    let mut options = options;
    if let (Some(a), Some(nom)) = (l.agent_id, &l.agent) {
        if !options.iter().any(|(v, _)| *v == a.to_string()) {
            options.push((a.to_string(), nom.clone()));
        }
    }
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{titre.clone()}</strong>
                {l.titulaire_actuel.map(|t| view! { <Badge libelle=format!("Aujourd'hui : {t}") ton=TonEtat::Neutre/> })}
            </div>
            {match modifiable {
                true => view! {
                    <div class="vis-formulaire">
                        <Selection id=format!("pra-a-{id}") libelle=format!("Titulaire, {titre}") valeur=c.agent options=options/>
                        <ChampTexte id=format!("pra-h-{id}") libelle="Heures (si différentes)" valeur=c.heures inputmode="decimal"/>
                    </div>
                }.into_any(),
                false => view! { <p>{l.agent.unwrap_or_else(|| "Sans titulaire".into())}</p> }.into_any(),
            }}
        </li>
    }
}
