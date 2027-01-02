//! Activités périscolaires côté famille (socle 43, lot P1) : `/web/activites-enfant`. Pour chaque enfant sous
//! l'autorité du compte : activités ouvertes, état de l'inscription, demande ou retrait, calendrier des séances
//! des 30 prochains jours (séances annulées signalées). Le serveur décide ; l'écran affiche ses refus.

use ent_types::periscolaire::{ActiviteFamilleDto, SeanceFamilleDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

#[component]
pub fn PageActivitesEnfant() -> impl IntoView {
    let activites = LocalResource::new(|| async { session::client().famille_activites().await });
    let calendrier =
        LocalResource::new(|| async { session::client().famille_calendrier_periscolaire().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        activites.refetch();
        calendrier.refetch();
    }));
    view! {
        <Title text="Activités de mon enfant"/>
        <EnTetePage
            titre="Activités de mon enfant".to_string()
            sous_titre="Études, ateliers et accompagnement : inscription, liste d'attente et prochaines séances.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><a href="/web/covoiturage">"Covoiturage entre familles"</a></p>
        <super::services::InfosFamille/>
        <EtatCars/>
        {move || match activites.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des activités…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => {
                view! { <EtatVide titre="Aucune activité" message="Aucune activité n'est ouverte pour vos enfants."/> }.into_any()
            }
            Some(Ok(l)) => view! {
                <section class="per-section" aria-labelledby="fam-activites">
                    <h2 id="fam-activites" class="vs-section-titre">"Activités"</h2>
                    <ul class="per-liste">
                        {l.into_iter().map(|a| view! { <CarteActivite a=a ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
        {move || match calendrier.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du calendrier…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| calendrier.refetch())/> }.into_any(),
            Some(Ok(s)) => view! { <Calendrier seances=s ecriture=ecriture/> }.into_any(),
        }}
    }
}

/// État des transports du jour (R-PS37) : ouvert à toutes les familles, l'absence d'avis n'est pas une assurance.
#[component]
fn EtatCars() -> impl IntoView {
    let etat = LocalResource::new(|| async { session::client().famille_etat_transports().await });
    view! {
        {move || etat.get().and_then(Result::ok).map(|l| view! {
            <section class="per-section" aria-labelledby="fam-cars">
                <h2 id="fam-cars" class="vs-section-titre">"Transports aujourd'hui"</h2>
                {if l.is_empty() {
                    view! { <p class="texte-attenue">"Aucune perturbation signalée. Cela ne garantit pas que les cars roulent normalement."</p> }.into_any()
                } else {
                    view! {
                        <ul class="per-liste" role="status">
                            {l.into_iter().map(|e| view! {
                                <li class="per-ligne">
                                    <strong>{e.ligne_libelle}</strong>
                                    <span>{super::transports::libelle_perturbation(&e.nature, e.retard_minutes)}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            </section>
        })}
    }
}

#[component]
fn CarteActivite(a: ActiviteFamilleDto, ecriture: Ecriture) -> impl IntoView {
    let (activite_id, eleve_id) = (a.activite.id, a.eleve_id);
    let inscription = a.inscription_id;
    let etat = a.inscription_etat.clone();
    let actif = matches!(
        etat.as_deref(),
        Some("inscrit" | "attente" | "attente_autorisation" | "proposee")
    );
    let ton = match etat.as_deref() {
        Some("inscrit") => TonEtat::Ok,
        Some(_) => TonEtat::Info,
        None => TonEtat::Neutre,
    };
    let titre = a.activite.libelle.clone();
    view! {
        <li class="per-carte">
            <div class="per-carte__tete">
                <strong>{a.activite.libelle.clone()}</strong>
                <span class="texte-attenue">{a.eleve_libelle.clone()}</span>
                {etat.as_deref().map(|e| view! { <Badge libelle=libelle_etat_inscription(e).to_string() ton=ton/> })}
            </div>
            <p class="texte-attenue">{phrase_horaire(&a.activite)}</p>
            <div class="per-carte__actions">
                {(etat.as_deref() == Some("proposee")).then(|| view! {
                    <Bouton
                        variante=Variante::Primaire
                        libelle_accessible=format!("Prendre la place : {titre}")
                        en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let Some(id) = inscription else { return };
                            ecriture.lancer(async move {
                                session::client().famille_accepter_place(id).await?;
                                Ok("La place est à votre enfant.".to_string())
                            });
                        })
                    >
                        "Prendre la place"
                    </Bouton>
                })}
                {if actif {
                    view! {
                        <Bouton
                            variante=Variante::Secondaire
                            libelle_accessible=format!("Retirer l'inscription : {titre}")
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                let Some(id) = inscription else { return };
                                ecriture.lancer(async move {
                                    session::client().famille_retirer_inscription(id).await?;
                                    Ok("Inscription retirée.".to_string())
                                });
                            })
                        >
                            "Retirer l'inscription"
                        </Bouton>
                    }.into_any()
                } else {
                    view! {
                        <Bouton
                            variante=Variante::Primaire
                            libelle_accessible=format!("Inscrire mon enfant : {titre}")
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    let i = session::client().famille_demander_inscription(activite_id, eleve_id).await?;
                                    Ok(if i.etat == "attente" {
                                        "L'activité est complète : votre enfant est sur liste d'attente.".to_string()
                                    } else {
                                        "Inscription enregistrée.".to_string()
                                    })
                                });
                            })
                        >
                            "Inscrire mon enfant"
                        </Bouton>
                    }.into_any()
                }}
            </div>
        </li>
    }
}

#[component]
fn Calendrier(seances: Vec<SeanceFamilleDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <section class="per-section" aria-labelledby="fam-calendrier">
            <h2 id="fam-calendrier" class="vs-section-titre">"Prochaines séances (30 jours)"</h2>
            {if seances.is_empty() {
                view! { <EtatVide titre="Aucune séance" message="Aucune séance prévue dans les 30 prochains jours."/> }.into_any()
            } else {
                view! {
                    <ul class="per-liste">
                        {seances.into_iter().map(|s| {
                            let annulee = s.etat == "annulee";
                            let (seance, eleve, absent) = (s.seance_id, s.eleve_id, s.absent_annonce);
                            let depart = s.depart_annonce;
                            view! {
                                <li class="per-ligne">
                                    <strong>{date_complete(s.jour)}</strong>
                                    <span>{format!("{} · {} · {}–{}", s.eleve_libelle, s.activite_libelle, heure(s.heure_debut), heure(s.heure_fin))}</span>
                                    {annulee.then(|| view! { <Badge libelle="Annulée".to_string() ton=TonEtat::Mal/> })}
                                    {absent.then(|| view! { <Badge libelle="Absence annoncée".to_string() ton=TonEtat::Info/> })}
                                    {depart.map(|h| view! { <Badge libelle=format!("Départ annoncé à {}", heure(h)) ton=TonEtat::Info/> })}
                                    {(!annulee).then(|| view! { <DepartAnticipe seance=seance eleve=eleve annonce=depart.is_some() ecriture=ecriture/> })}
                                    {(!annulee).then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().famille_absence_periscolaire(seance, eleve, !absent).await?;
                                            Ok(if absent { "Absence retirée." } else { "L'établissement est prévenu." }.to_string())
                                        }))>{if absent { "Finalement, viendra" } else { "Ne viendra pas" }}</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
}

/// Départ anticipé annoncé : l'enfant reste attendu, les encadrants voient l'annonce.
#[component]
fn DepartAnticipe(seance: Uuid, eleve: Uuid, annonce: bool, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let heure_saisie = RwSignal::new(String::new());
    let avec = RwSignal::new(String::new());
    view! {
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Partira plus tôt"</Bouton>
        {move || ouvert.get().then(|| view! {
            <ChampTexte id=format!("fam-depart-{seance}-{eleve}") libelle="Heure du départ" valeur=heure_saisie genre="time"/>
            <ChampTexte id=format!("fam-avec-{seance}-{eleve}") libelle="Qui vient (facultatif)" valeur=avec/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(h) = chrono::NaiveTime::parse_from_str(&heure_saisie.get_untracked(), "%H:%M") else { return };
                let a = avec.get_untracked();
                ecriture.lancer(async move {
                    session::client().famille_depart_annonce(seance, eleve, Some(h), &a, false).await?;
                    Ok("Départ annoncé. L'enfant reste attendu jusqu'à son départ.".to_string())
                });
            })>"Annoncer"</Bouton>
            {annonce.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().famille_depart_annonce(seance, eleve, None, "", true).await?;
                    Ok("Annonce de départ retirée.".to_string())
                }))>"Retirer l'annonce"</Bouton>
            })}
        })}
    }
}
