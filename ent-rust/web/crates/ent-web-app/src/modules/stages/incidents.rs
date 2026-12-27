//! Incidents d'un stage, sur la fiche de suivi : arrêts, rupture, jour au lycée, accident, organisme interdit,
//! et l'alerte « ni en entreprise ni au lycée » de la liste. Le serveur décide des droits et des dates.

use chrono::NaiveDate;
use ent_types::stages_incidents::*;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, LienBouton, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_en_phrase;

fn jour(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, t)| ((*c).to_string(), (*t).to_string()))
        .collect()
}

fn libelle(l: &[(&str, &str)], code: &str) -> String {
    l.iter()
        .find(|x| x.0 == code)
        .map_or(code, |x| x.1)
        .to_string()
}

fn phrase_arret(a: &ArretStageDto) -> String {
    let (nom, motifs): (&str, &[(&str, &str)]) = match a.type_arret.as_str() {
        "suspension" => ("Suspension", &MOTIFS_SUSPENSION),
        "interruption" => ("Interruption", &MOTIFS_INTERRUPTION),
        _ => ("Rupture", &MOTIFS_RUPTURE),
    };
    let quand = match (a.type_arret.as_str(), a.au) {
        ("rupture", _) => format!("à effet du {}", date_en_phrase(a.du)),
        (_, Some(f)) if f < a.du => format!("le {}, levée le jour même", date_en_phrase(a.du)),
        (_, Some(f)) => format!("du {} au {}", date_en_phrase(a.du), date_en_phrase(f)),
        (_, None) => format!("depuis le {}", date_en_phrase(a.du)),
    };
    match &a.motif_code {
        Some(m) => format!("{nom} {quand} · {}", libelle(motifs, m)),
        None => format!("{nom} {quand}"),
    }
}

/// Les absences signalées pour des élèves que personne n'a vus au lycée.
#[component]
pub fn AlertesIntrouvables() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().stages_alertes_introuvables().await });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="stg-groupe" aria-labelledby="stg-h-introuvables">
                <h2 id="stg-h-introuvables">"Ni en entreprise ni au lycée"</h2>
                <ul class="stg-liste">
                    {l.into_iter().map(|a| view! {
                        <li class="stg-carte">
                            <strong>{a.eleve}</strong>
                            {format!(" · absence signalée par {} le {}", a.organisme, date_en_phrase(a.jour))}
                            <LienBouton href=format!("/web/stages/suivis/{}", a.stage_id) variante=Variante::Secondaire>
                                "Ouvrir le suivi"
                            </LienBouton>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
pub fn Incidents(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().stages_incidents(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-incidents">
            <h2 id="stg-h-incidents">"Incidents, interruptions et rupture"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des incidents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Panneau id=id d=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Panneau(id: Uuid, d: IncidentsStageDto, ecriture: Ecriture) -> impl IntoView {
    let rien = d.arrets.is_empty() && d.accidents.is_empty() && d.jours_au_lycee.is_empty();
    let lycee = (!d.jours_au_lycee.is_empty()).then(|| {
        let j: Vec<String> = d
            .jours_au_lycee
            .iter()
            .map(|j| date_en_phrase(*j))
            .collect();
        format!("Jours au lycée : {}", j.join(", "))
    });
    let peut_piece = d.peut_accident;
    view! {
        {rien.then(|| view! { <p class="texte-attenue">"Rien à signaler."</p> })}
        {d.organisme_interdit.then(|| view! { <Alerte niveau=Niveau::Erreur titre="Cet organisme est interdit."/> })}
        {(!d.autres_stages.is_empty()).then(|| view! {
            <p>{format!("Autres stages à réexaminer chez lui : {}", d.autres_stages.join(", "))}</p>
        })}
        <ul class="stg-liste">
            {d.arrets.iter().map(|a| view! { <li class="stg-carte">{phrase_arret(a)}</li> }).collect_view()}
            {d.accidents.iter().map(|a| {
                let attendu = if a.circuit == "organisme" {
                    "copie de la déclaration de l'organisme"
                } else {
                    "déclaration d'accident scolaire de l'établissement"
                };
                let suite = match a.piece_recue_le {
                    Some(r) => format!("{attendu} : reçue le {}", date_en_phrase(r)),
                    None => format!("{attendu} : attendue avant le {}", date_en_phrase(a.echeance)),
                };
                let aid = a.id;
                let manque = a.piece_recue_le.is_none() && peut_piece;
                view! {
                    <li class="stg-carte">
                        <strong>{format!("Accident du {}", date_en_phrase(a.survenu_le))}</strong>
                        <p>{suite}</p>
                        {a.en_retard.then(|| view! { <Alerte niveau=Niveau::Erreur titre="Échéance dépassée."/> })}
                        {manque.then(|| view! { <Piece id=id accident=aid ecriture=ecriture/> })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {lycee.map(|l| view! { <p>{l}</p> })}
        {(d.jours_a_rattraper > 0).then(|| view! {
            <p>{format!("{} jour(s) à rattraper ou à valider autrement.", d.jours_a_rattraper)}</p>
        })}
        {d.peut_jour_lycee.then(|| view! { <JourAuLycee id=id ecriture=ecriture/> })}
        {d.peut_reprendre.then(|| view! { <Reprise id=id ecriture=ecriture/> })}
        {d.peut_accident.then(|| view! { <Accident id=id ecriture=ecriture/> })}
        {d.peut_suspendre.then(|| view! {
            <Arret id=id geste="suspension" titre="Suspendre immédiatement" motifs=&MOTIFS_SUSPENSION date="" ecriture=ecriture/>
        })}
        {d.peut_interrompre.then(|| view! {
            <Arret id=id geste="interruption" titre="Interrompre" motifs=&MOTIFS_INTERRUPTION
                date="Premier jour arrêté (aujourd'hui si vide)" ecriture=ecriture/>
        })}
        {d.peut_rompre.then(|| view! {
            <Arret id=id geste="rupture" titre="Rompre la convention" motifs=&MOTIFS_RUPTURE
                date="Date d'effet (aujourd'hui si vide)" ecriture=ecriture/>
        })}
        {d.peut_interdire.then(|| view! { <Interdiction id=id ecriture=ecriture/> })}
    }
}

/// `date` vide : le geste est immédiat.
#[component]
fn Arret(
    id: Uuid,
    geste: &'static str,
    titre: &'static str,
    motifs: &'static [(&'static str, &'static str)],
    date: &'static str,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(motifs[0].0.to_string());
    let quand = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    let lancer = move |_| {
        ecriture.lancer(async move {
            let b = ArretStageBody { motif_code: motif.get_untracked(), date: jour(&quand.get_untracked()) };
            session::client().stages_arreter(id, geste, &b).await?;
            Ok("Décision enregistrée. L'appel en tient compte et les personnes concernées sont prévenues.".to_string())
        });
    };
    view! {
        <details class="stg-carte">
            <summary>{titre}</summary>
            <Selection id=format!("stg-{geste}-motif") libelle="Motif" valeur=motif options=options(motifs)/>
            {(!date.is_empty()).then(|| view! {
                <ChampTexte id=format!("stg-{geste}-date") libelle=date valeur=quand genre="date"/>
            })}
            <Case id=format!("stg-{geste}-ok") libelle="Je confirme : la famille, le référent et la direction seront prévenus" coche=confirme/>
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(lancer)>
                {titre}
            </Bouton>
        </details>
    }
}

#[component]
fn JourAuLycee(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let quand = RwSignal::new(String::new());
    let lancer = move |_| {
        let Some(j) = jour(&quand.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .stages_jour_au_lycee(id, &JourStageBody { jour: j })
                .await?;
            Ok("L'élève est attendu à l'appel ce jour-là.".to_string())
        });
    };
    view! {
        <details class="stg-carte">
            <summary>"Revenu au lycée un jour"</summary>
            <ChampTexte id="stg-lycee-jour" libelle="Jour" valeur=quand genre="date"/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(lancer)>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Reprise(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let quand = RwSignal::new(String::new());
    let lancer = move |_| {
        let Some(j) = jour(&quand.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .stages_reprendre(id, &JourStageBody { jour: j })
                .await?;
            Ok("Reprise enregistrée.".to_string())
        });
    };
    view! {
        <div class="stg-carte">
            <ChampTexte id="stg-reprise-jour" libelle="Premier jour de retour en entreprise" valeur=quand genre="date"/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(lancer)>"Reprendre le stage"</Bouton>
        </div>
    }
}

#[component]
fn Accident(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let survenu = RwSignal::new(String::new());
    let connu = RwSignal::new(String::new());
    let lieu = RwSignal::new("organisme".to_string());
    let lancer = move |_| {
        let Some(s) = jour(&survenu.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            let b = AccidentStageBody {
                survenu_le: s,
                connu_le: jour(&connu.get_untracked()),
                lieu: lieu.get_untracked(),
            };
            session::client().stages_ouvrir_accident(id, &b).await?;
            Ok("Dossier d'accident ouvert, la direction est prévenue.".to_string())
        });
    };
    view! {
        <details class="stg-carte">
            <summary>"Ouvrir un dossier d'accident"</summary>
            <p class="texte-attenue">"Aucune information médicale ici."</p>
            <ChampTexte id="stg-acc-jour" libelle="Jour de l'accident" valeur=survenu genre="date"/>
            <ChampTexte id="stg-acc-connu" libelle="Appris le (aujourd'hui si vide)" valeur=connu genre="date"/>
            <Selection id="stg-acc-lieu" libelle="Lieu" valeur=lieu options=options(&[
                ("organisme", "Dans l'organisme d'accueil"),
                ("trajet", "Sur le trajet"),
                ("autre", "Ailleurs"),
            ])/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(lancer)>"Ouvrir le dossier"</Bouton>
        </details>
    }
}

#[component]
fn Piece(id: Uuid, accident: Uuid, ecriture: Ecriture) -> impl IntoView {
    let quand = RwSignal::new(String::new());
    let lancer = move |_| {
        let Some(j) = jour(&quand.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .stages_piece_accident(id, accident, &JourStageBody { jour: j })
                .await?;
            Ok("Réception notée.".to_string())
        });
    };
    view! {
        <ChampTexte id=format!("stg-piece-{accident}") libelle="Pièce reçue le" valeur=quand genre="date"/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(lancer)>"Noter la réception"</Bouton>
    }
}

#[component]
fn Interdiction(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    let lancer = move |_| {
        ecriture.lancer(async move {
            let b = InterdireOrganismeStageBody {
                motif_texte: texte.get_untracked(),
            };
            session::client().stages_interdire_organisme(id, &b).await?;
            Ok("Organisme interdit.".to_string())
        });
    };
    view! {
        <details class="stg-carte">
            <summary>"Interdire cet organisme après un incident grave"</summary>
            <ZoneTexte id="stg-interdit-motif" libelle="Raison, sans nommer personne (300 caractères au plus)" valeur=texte/>
            <Case id="stg-interdit-ok" libelle="Je confirme : plus aucune convention avec cet organisme" coche=confirme/>
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(lancer)>
                "Interdire l'organisme"
            </Bouton>
        </details>
    }
}
