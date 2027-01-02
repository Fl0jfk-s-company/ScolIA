//! Suite des missions (socle 6, lots P4 et P6) : confier ou transférer une mission, reconduire celles de l'an passé,
//! expliquer pourquoi une personne voit un élève. Le serveur calcule et décide ; l'écran montre.

use ent_types::personnels_missions::{
    ExplicationAccesDto, MissionDto, ReconductionCibleBody, ReconductionDto, ReconduireMissionsBody,
};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    annees_reconduction, libelle_etat_reconduction, phrase_raison, pret_a_reconduire,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

pub type OptionsAgents = StoredValue<Vec<(String, String)>>;

fn uuid_choisi(s: RwSignal<String>, manque: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(&s.get_untracked()).map_err(|_| ApiError::Invalide(manque.into()))
}

fn date_choisie(s: RwSignal<String>) -> Result<chrono::NaiveDate, ApiError> {
    chrono::NaiveDate::parse_from_str(&s.get_untracked(), "%Y-%m-%d")
        .map_err(|_| ApiError::Invalide("indiquez une date".into()))
}

/// Passer une mission à quelqu'un d'autre. `definitif` : transfert par la direction ; sinon le titulaire la confie
/// jusqu'à une date et la garde.
#[component]
pub fn PasserLaMain(
    mission: MissionDto,
    definitif: bool,
    agents: OptionsAgents,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = mission.id;
    let agent = RwSignal::new(String::new());
    let date = RwSignal::new(match definitif {
        true => aujourdhui().to_string(),
        false => String::new(),
    });
    let valider = Callback::new(move |_| {
        ecriture.lancer(async move {
            let a = uuid_choisi(agent, "choisissez une personne")?;
            let d = date_choisie(date)?;
            let c = session::client();
            if definitif {
                let m = c.transferer_mission(id, a, d).await?;
                Ok(format!("Mission transférée à {}.", m.agent))
            } else {
                c.deleguer_mission(id, a, d).await?;
                Ok(format!(
                    "Mission confiée jusqu'au {}.",
                    d.format("%d/%m/%Y")
                ))
            }
        });
    });
    let (titre, quand) = match definitif {
        true => ("Transférer à un collègue", "À partir du"),
        false => ("Confier pendant mon absence", "Jusqu'au"),
    };
    view! {
        <details class="mis-suite">
            <summary>{titre}</summary>
            <div class="mis-formulaire">
                <Selection id=format!("mis-pm-a-{id}-{definitif}") libelle="Collègue" valeur=agent options=agents.get_value()/>
                <ChampTexte id=format!("mis-pm-d-{id}-{definitif}") libelle=quand valeur=date genre="date" requis=true/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Valider"</Bouton>
            </div>
        </details>
    }
}

// ---------------------------------------------------------------------------------------------
// Reconduction
// ---------------------------------------------------------------------------------------------

/// Reprendre d'une année sur l'autre : une proposition d'abord, puis l'application de ce qui est prêt.
#[component]
pub fn Reconduction(ecriture: Ecriture) -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().stages_annees().await });
    view! {
        <details class="mis-suite">
            <summary>"Préparer les missions de l'année suivante"</summary>
            {move || match annees.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=message_echec(e)/> }.into_any(),
                Some(Ok(l)) => match annees_reconduction(&l) {
                    None => view! { <EtatVide titre="Année suivante absente" message="Créez d'abord l'année scolaire suivante dans le référentiel."/> }.into_any(),
                    Some((source, cible)) => view! {
                        <Propositions source=source.id cible=cible.id libelle=format!("De {} vers {}", source.libelle, cible.libelle) du=cible.date_debut ecriture=ecriture/>
                    }.into_any(),
                },
            }}
        </details>
    }
}

#[component]
fn Propositions(
    source: Uuid,
    cible: Uuid,
    libelle: String,
    du: chrono::NaiveDate,
    ecriture: Ecriture,
) -> impl IntoView {
    let resultat = RwSignal::new(None::<ReconductionDto>);
    let classes = RwSignal::new(Vec::<ClasseApi>::new());
    // Mission → classe choisie pour l'année suivante.
    let choix = RwSignal::new(Vec::<(Uuid, RwSignal<String>)>::new());
    let demander = move |appliquer: bool| {
        Callback::new(move |_| {
            let cibles = choix.with_untracked(|l| {
                l.iter()
                    .filter_map(|(m, s)| {
                        Some(ReconductionCibleBody {
                            mission_id: *m,
                            cible_id: Uuid::parse_str(&s.get_untracked()).ok()?,
                        })
                    })
                    .collect::<Vec<_>>()
            });
            ecriture.lancer(async move {
                let c = session::client();
                if classes.with_untracked(Vec::is_empty) {
                    classes.set(c.classes(du).await.unwrap_or_default());
                }
                let r = c
                    .reconduire_missions(&ReconduireMissionsBody {
                        annee_source_id: source,
                        annee_cible_id: cible,
                        appliquer,
                        cibles,
                    })
                    .await?;
                let faites = r.propositions.iter().filter(|p| p.appliquee).count();
                let n = r.propositions.len();
                if !appliquer {
                    choix.set(
                        r.propositions
                            .iter()
                            .filter(|p| p.etat == "cible_a_choisir")
                            .map(|p| (p.mission_id, RwSignal::new(String::new())))
                            .collect(),
                    );
                }
                resultat.set(Some(r));
                Ok(match appliquer {
                    true => format!("{faites} mission(s) reconduite(s)."),
                    false => format!("{n} mission(s) à examiner. Rien n'est encore enregistré."),
                })
            });
        })
    };
    let signal_de =
        move |id: Uuid| choix.with(|l| l.iter().find(|(m, _)| *m == id).map(|(_, s)| *s));
    view! {
        <p class="texte-attenue">{libelle}</p>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=demander(false)>"Voir ce qui serait repris"</Bouton>
        {move || resultat.get().map(|r| {
            let pretes = pret_a_reconduire(&r) || choix.with(|l| l.iter().any(|(_, s)| s.with(|v| !v.is_empty())));
            let options: Vec<(String, String)> = std::iter::once((String::new(), "Ne pas reprendre".to_string()))
                .chain(classes.get().into_iter().map(|c| (c.id.to_string(), c.libelle)))
                .collect();
            view! {
                <ul class="mis-liste">
                    {r.propositions.into_iter().map(|p| {
                        let (etat, ton) = libelle_etat_reconduction(&p);
                        let a_choisir = (p.etat == "cible_a_choisir" && !p.appliquee && !p.vise_groupe).then(|| signal_de(p.mission_id)).flatten();
                        let options = options.clone();
                        view! {
                            <li class="mis-ligne">
                                <div class="mis-ligne__tete">
                                    <strong>{p.type_libelle.clone()}</strong>
                                    <span>{p.agent.clone()}</span>
                                    <Badge libelle=etat ton=ton/>
                                </div>
                                {a_choisir.map(|s| view! {
                                    <Selection id=format!("mis-rec-{}", p.mission_id) libelle="Classe de l'année suivante" valeur=s options=options/>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {pretes.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=demander(true)>"Reconduire ces missions"</Bouton>
                })}
            }
        })}
    }
}

// ---------------------------------------------------------------------------------------------
// Explication d'un accès
// ---------------------------------------------------------------------------------------------

#[component]
pub fn ExpliquerAcces(agents: OptionsAgents, ecriture: Ecriture) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let reponse = RwSignal::new(None::<(String, ExplicationAccesDto)>);
    let choisir = Callback::new(move |(eleve, nom): (Uuid, String)| {
        ecriture.lancer(async move {
            let a = uuid_choisi(agent, "choisissez d'abord la personne")?;
            let e = session::client().expliquer_acces(a, eleve).await?;
            reponse.set(Some((nom, e)));
            Ok("Réponse affichée.".to_string())
        });
    });
    view! {
        <details class="mis-suite">
            <summary>"Pourquoi cette personne voit-elle cet élève ?"</summary>
            <p class="texte-attenue">"Votre recherche est inscrite au journal de l'établissement."</p>
            <Selection id="mis-exp-agent" libelle="Personne" valeur=agent options=agents.get_value()/>
            <RechercheEleve id="mis-exp-eleve" libelle="Élève" on_choisir=choisir/>
            {move || reponse.get().map(|(nom, e)| view! {
                <div role="status">
                    <p><strong>{nom}</strong> " : " {match e.voit { true => "cette personne voit l'élève.", false => "cette personne ne voit pas l'élève." }}</p>
                    <ul class="mis-avertissements">
                        {e.raisons.iter().map(|r| view! {
                            <li>
                                {phrase_raison(r)}
                                {r.lecture_seule.then(|| view! { " " <Badge libelle="Lecture seule" ton=TonEtat::Neutre/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                </div>
            })}
        </details>
    }
}
