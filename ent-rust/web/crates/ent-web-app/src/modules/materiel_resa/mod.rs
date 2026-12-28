//! Matériel réservé (socle 44, lot RM3) : retirer, rendre, reporter un bien en panne, carnet du véhicule, salles à
//! préparer. La réservation elle-même se fait sur la page « Matériel ». Aucune règle ici : le serveur décide.

use ent_types::materiel_resa::{
    RemplacerDto, RenduSaisieDto, ResaDto, ResaTableauDto, RetraitSaisieDto, VehiculeSaisieDto,
};
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

const CONSTATS: [(&str, &str); 3] = [
    ("bon", "Bon état"),
    ("abime", "Abîmé"),
    ("incomplet", "Incomplet"),
];
const INCIDENTS: [(&str, &str); 5] = [
    ("", "Aucun incident"),
    ("accrochage", "Accrochage"),
    ("panne", "Panne"),
    ("infraction", "Infraction"),
    ("autre", "Autre"),
];

fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

fn non_vide(v: String) -> Option<String> {
    Some(v).filter(|x| !x.trim().is_empty())
}

#[component]
pub fn PageResaMateriel() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().resa_tableau().await });
    let salles = LocalResource::new(|| async { session::client().resa_mises_en_place().await });
    let carnet = LocalResource::new(|| async { session::client().resa_carnet().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        tableau.refetch();
        salles.refetch();
        carnet.refetch();
    }));
    view! {
        <Title text="Matériel réservé"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Matériel réservé".to_string()
            sous_titre="Retirer, rendre, préparer les salles.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Reservations t=t ecriture=ecriture/> }.into_any(),
        }}
        <section aria-labelledby="resa-salles">
            <h2 id="resa-salles" class="vs-section-titre">"Salles à préparer"</h2>
            {move || salles.get().and_then(Result::ok).map(|l| if l.is_empty() {
                view! { <p class="texte-attenue">"Rien à préparer cette semaine."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|m| {
                            let id = m.reservation_id;
                            let mut texte = format!("{} · {} · {} · à faire le {}", m.salle, date_heure_paris(m.debut), m.consigne, m.a_faire_le.format("%d/%m/%Y"));
                            if let Some(n) = m.effectif {
                                texte.push_str(&format!(" · {n} personnes"));
                            }
                            if m.interventions_ouvertes > 0 {
                                texte.push_str(" · intervention ouverte dans cette salle");
                            }
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {if m.fait {
                                        view! { <span class="texte-attenue">"Fait"</span> }.into_any()
                                    } else {
                                        view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().resa_mise_en_place_faite(id).await?;
                                                    Ok("Salle préparée.".to_string())
                                                })
                                            })>"Fait"</Bouton>
                                        }.into_any()
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            })}
        </section>
        {move || carnet.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="resa-carnet">
                <h2 id="resa-carnet" class="vs-section-titre">"Carnet de bord"</h2>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|c| {
                        let retour = c.km_retour.map_or_else(|| "en route".to_string(), |k| format!("{k} km"));
                        view! {
                            <li class="voy-ligne"><span>{format!("{} · {} · {} · {} km → {retour}{}{}",
                                c.etiquette, date_heure_paris(c.le), c.conducteur.unwrap_or_default(), c.km_depart,
                                c.incident.map(|i| format!(" · {i}")).unwrap_or_default(),
                                c.observation.map(|o| format!(" · {o}")).unwrap_or_default())}</span></li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Reservations(t: ResaTableauDto, ecriture: Ecriture) -> impl IntoView {
    let gerer = t.gerer;
    let vehicule = RwSignal::new(
        t.reservations
            .first()
            .map(|r| r.bien_id.to_string())
            .unwrap_or_default(),
    );
    let mut biens: Vec<(String, String)> = t
        .reservations
        .iter()
        .map(|r| {
            (
                r.bien_id.to_string(),
                format!("{} · {}", r.etiquette, r.libelle),
            )
        })
        .collect();
    biens.sort();
    biens.dedup();
    let permis = RwSignal::new("permis_b".to_string());
    let assurance = RwSignal::new(String::new());
    let controle = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="resa-liste">
            <h2 id="resa-liste" class="vs-section-titre">"Réservations"</h2>
            {t.reservations.is_empty().then(|| view! { <p class="texte-attenue">"Aucune réservation. Réservez depuis la page Matériel."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {t.reservations.into_iter().map(|r| view! { <Ligne r=r ecriture=ecriture/> }).collect_view()}
            </ul>
            {(gerer && !biens.is_empty()).then(|| view! {
                <details>
                    <summary>"Déclarer un véhicule"</summary>
                    <Selection id="veh-bien" libelle="Bien réservé" valeur=vehicule options=biens/>
                    <Selection id="veh-permis" libelle="Permis exigé" valeur=permis options=options(&[("permis_b", "Permis B"), ("permis_transport", "Transport en commun")])/>
                    <ChampTexte id="veh-assurance" libelle="Assurance jusqu'au" valeur=assurance genre="date"/>
                    <ChampTexte id="veh-ct" libelle="Contrôle technique jusqu'au" valeur=controle genre="date"/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(bien_id) = vehicule.get_untracked().parse::<Uuid>() else { return };
                        let s = VehiculeSaisieDto {
                            bien_id,
                            permis: permis.get_untracked(),
                            assurance_jusqu_au: assurance.get_untracked().parse().ok(),
                            controle_jusqu_au: controle.get_untracked().parse().ok(),
                        };
                        ecriture.lancer(async move {
                            session::client().resa_vehicule(&s).await?;
                            Ok("Véhicule enregistré.".to_string())
                        })
                    })>"Enregistrer"</Bouton>
                </details>
            })}
        </section>
    }
}

#[component]
fn Ligne(r: ResaDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let mut texte = format!(
        "{} · {} · du {} au {} · {}",
        r.etiquette,
        r.libelle,
        date_heure_paris(r.debut),
        date_heure_paris(r.fin),
        r.intitule
    );
    if r.conflit.is_some() {
        texte.push_str(" · EN CONFLIT : matériel hors service");
    } else if r.rendu {
        texte.push_str(" · rendu");
    } else if r.retire {
        texte.push_str(" · retiré");
    }
    let km = RwSignal::new(String::new());
    let constat = RwSignal::new("bon".to_string());
    let observation = RwSignal::new(String::new());
    let incident = RwSignal::new(String::new());
    let vehicule = r.vehicule;
    let conflit = r.conflit.is_some();
    let choix = LocalResource::new(move || async move {
        if conflit {
            session::client().resa_remplacements(id).await
        } else {
            Ok(Vec::new())
        }
    });
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {conflit.then(|| view! {
                {move || choix.get().and_then(Result::ok).map(|l| if l.is_empty() {
                    view! { <span class="texte-attenue">"Aucun remplacement libre."</span> }.into_any()
                } else {
                    l.into_iter().map(|b| {
                        let bien_id = b.bien_id;
                        view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().resa_remplacer(id, &RemplacerDto { bien_id }).await?;
                                    Ok("Réservation reportée.".to_string())
                                })
                            })>{format!("Prendre {} · {}", b.etiquette, b.libelle)}</Bouton>
                        }
                    }).collect_view().into_any()
                })}
            })}
            {(!r.retire && !conflit).then(|| view! {
                {vehicule.then(|| view! { <ChampTexte id=format!("resa-km-{id}") libelle="Kilométrage au départ" valeur=km genre="number"/> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let s = RetraitSaisieDto { etat_depart: None, km_depart: km.get_untracked().parse().ok() };
                    ecriture.lancer(async move {
                        session::client().resa_retirer(id, &s).await?;
                        Ok("Matériel retiré.".to_string())
                    })
                })>"Retirer"</Bouton>
            })}
            {(r.retire && !r.rendu).then(|| view! {
                <Selection id=format!("resa-constat-{id}") libelle="État au retour" valeur=constat options=options(&CONSTATS)/>
                <ChampTexte id=format!("resa-obs-{id}") libelle="Observation (obligatoire si abîmé ou incomplet)" valeur=observation/>
                {vehicule.then(|| view! {
                    <ChampTexte id=format!("resa-kmr-{id}") libelle="Kilométrage au retour" valeur=km genre="number"/>
                    <Selection id=format!("resa-inc-{id}") libelle="Incident" valeur=incident options=options(&INCIDENTS)/>
                })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let s = RenduSaisieDto {
                        constat: constat.get_untracked(),
                        observation: non_vide(observation.get_untracked()),
                        km_retour: km.get_untracked().parse().ok(),
                        incident: non_vide(incident.get_untracked()),
                    };
                    ecriture.lancer(async move {
                        session::client().resa_rendre(id, &s).await?;
                        Ok("Matériel rendu.".to_string())
                    })
                })>"Rendre"</Bouton>
            })}
        </li>
    }
}
