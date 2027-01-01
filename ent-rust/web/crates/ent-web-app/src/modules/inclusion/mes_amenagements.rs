//! « Mes aménagements » (socle 35, W2) : `/web/inclusion/mes-amenagements`. L'élève voit ses propres mesures
//! expliquées avec des mots simples et peut dire si une mesure l'aide ou le gêne ; la famille choisit d'abord un
//! enfant et voit les mêmes mesures, **sans** l'avis de l'élève (le serveur ne le lui rend pas) et sans bouton d'avis.
//! Rien n'est rafraîchi tout seul : chaque lecture est tracée côté serveur. Le serveur reste juge (403 affiché).

use ent_types::inclusion::MaMesureDto;
use ent_web_api::Enfant;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;

use super::confiance::{ConfieAMoi, MaPersonneDeConfiance};
use super::dispositifs_modele::{libelle_bilan_objectif, libelle_nature_dispositif};
use super::mes_amenagements_modele::{
    avis_proposes, lecteur, libelle_avis, peut_donner_avis, phrase_avis, Lecteur,
};
use super::modeles_modele::resultat_incertain;
use super::pilotage_modele::{libelle_sens, libelle_statut_demande, libelle_statut_liaison};
use super::suivi_modele::libelle_reponse;
use crate::composants_metier::choix_enfant::{enfant_choisi, ChoixEnfant};
use crate::noyau::acces_inclusion::AccesInclusion;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PageMesAmenagements() -> impl IntoView {
    let acces = LocalResource::new(|| async { session::client().inclusion_mes_acces().await });
    let moi = LocalResource::new(|| async { session::client().moi_securite().await });
    view! {
        <Title text="Mes aménagements"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes aménagements".to_string()
            sous_titre="Ce qui est mis en place pour aider à apprendre, expliqué simplement.".to_string()
        />
        {move || match (acces.get(), moi.get()) {
            (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Vérification de vos accès…"/> }.into_any(),
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| acces.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| moi.refetch())/> }.into_any(),
            (Some(Ok(dto)), Some(Ok(m))) => {
                let a = AccesInclusion::new(dto);
                match lecteur(a.eleve(), m.eleve_id, a.famille()) {
                    Lecteur::Eleve(id) => view! { <Mesures eleve=id lecteur=Lecteur::Eleve(id)/> }.into_any(),
                    Lecteur::Famille => view! { <ChoixFamille/> <ConfieAMoi/> }.into_any(),
                    Lecteur::Aucun => view! {
                        <AccesRefuse message="Cet écran est réservé aux élèves et aux responsables d'élèves."/>
                    }.into_any(),
                }
            }
        }}
    }
}

#[component]
fn ChoixFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/> }.into_any(),
            Some(Ok(l)) => view! { <ContenuFamille enfants=l/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuFamille(enfants: Vec<Enfant>) -> impl IntoView {
    // L'enfant affiché d'emblée est un des siens : un élève dont on n'est que le proche n'ouvre que des refus.
    let choix = RwSignal::new(
        enfants
            .iter()
            .find(|e| e.peut_justifier_absence || e.peut_autoriser_sorties)
            .or_else(|| enfants.first())
            .map(|e| e.id.to_string())
            .unwrap_or_default(),
    );
    let liste = StoredValue::new(enfants.clone());
    let courant =
        Memo::new(move |_| enfant_choisi(&liste.get_value(), Uuid::parse_str(&choix.get()).ok()));
    view! {
        <ChoixEnfant enfants=enfants choisi=choix/>
        <Alerte
            niveau=Niveau::Info
            titre="Vous voyez ici ce qui est mis en place pour votre enfant. L'avis que votre enfant donne sur ses mesures lui appartient : il ne vous est pas montré."
        />
        {move || courant.get().map(|id| view! {
            <Mesures eleve=id lecteur=Lecteur::Famille/>
            <MaPersonneDeConfiance eleve=id/>
        })}
    }
}

#[component]
fn Mesures(eleve: Uuid, lecteur: Lecteur) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().inclusion_mes_mesures(eleve).await },
        );
    view! {
        <section aria-labelledby="inc-am-titre">
            <h2 id="inc-am-titre" class="vs-section-titre">"Mesures en place"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des mesures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune mesure" message="Aucune mesure n'est en place pour le moment."/>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeMesures mesures=l eleve=eleve lecteur=lecteur liste=liste/> }.into_any(),
            }}
            <MesSignalements/>
            <MonSuivi eleve=eleve/>
            <MesReponses eleve=eleve/>
        </section>
    }
}

#[component]
fn ListeMesures(
    mesures: Vec<MaMesureDto>,
    eleve: Uuid,
    lecteur: Lecteur,
    liste: LocalResource<Result<Vec<MaMesureDto>, ent_web_api::ApiError>>,
) -> impl IntoView {
    let incertain = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let donner = Callback::new(move |(code, avis): (String, &'static str)| {
        incertain.set(false);
        ecriture.lancer(async move {
            match session::client()
                .inclusion_donner_retour(eleve, &code, avis)
                .await
            {
                Ok(()) => Ok(format!(
                    "Ton avis est enregistré : « {} ».",
                    libelle_avis(avis)
                )),
                Err(e) => {
                    // L'avis a pu être enregistré malgré l'erreur : on relit les mesures avant tout nouvel essai.
                    if resultat_incertain(&e) {
                        incertain.set(true);
                        liste.refetch();
                    }
                    Err(e)
                }
            }
        });
    });
    let avec_avis = peut_donner_avis(&lecteur);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || incertain.get().then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Ton avis a peut-être été enregistré malgré l'erreur : vérifie ci-dessous avant de réessayer."/>
        })}
        <ul class="jvs-liste">
            {mesures.into_iter().map(|m| {
                let code = m.code.clone();
                let phrase = avec_avis.then(|| phrase_avis(&m));
                let courant = m.avis.clone();
                let libelle_mesure = m.libelle.clone();
                view! {
                    <li class="jvs-ligne">
                        <div>
                            <strong>{m.libelle.clone()}</strong>
                            {courant.clone().filter(|_| avec_avis).map(|a| view! {
                                " " <Badge libelle=libelle_avis(&a) ton=TonEtat::Info/>
                            })}
                        </div>
                        <p>{m.explication.clone()}</p>
                        <Signaler eleve=eleve code=m.code.clone() libelle=m.libelle.clone() ecriture=ecriture/>
                        {avec_avis.then(|| view! {
                            <div role="group" aria-label=format!("Ton avis sur « {libelle_mesure} »")>
                                <p class="texte-attenue">{phrase}</p>
                                {avis_proposes().into_iter().map(|(a, l)| {
                                    let code = code.clone();
                                    let libelle_acc = format!("{l} : {libelle_mesure}");
                                    view! {
                                        <Bouton
                                            variante=Variante::Secondaire
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            libelle_accessible=libelle_acc
                                            on_click=Callback::new(move |_| donner.run((code.clone(), a)))
                                        >
                                            {l}
                                        </Bouton>
                                    }
                                }).collect_view()}
                            </div>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// Une mesure prévue qui n'est pas appliquée : le référent reçoit le signalement, sans nom de professeur.
#[component]
fn Signaler(eleve: Uuid, code: String, libelle: String, ecriture: Ecriture) -> impl IntoView {
    view! {
        <Bouton
            variante=Variante::Discret
            desactive=Signal::derive(move || ecriture.en_cours.get())
            libelle_accessible=format!("Signaler que « {libelle} » n'est pas appliqué")
            on_click=Callback::new(move |_| {
                let code = code.clone();
                ecriture.lancer(async move {
                    session::client().inclusion_signaler_non_application(eleve, &code).await?;
                    Ok("Signalement envoyé au référent. La réponse apparaîtra plus bas.".to_string())
                });
            })
        >
            "Ce n'est pas appliqué"
        </Bouton>
    }
}

#[component]
fn MesSignalements() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_mes_signalements().await });
    view! {
        <h2 class="vs-section-titre">"Mes signalements"</h2>
        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| liste.refetch())>"Actualiser"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun signalement."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|s| view! {
                        <li class="jvs-ligne">
                            <strong>{s.libelle}</strong>
                            {format!(" : envoyé le {}, {}", date_heure_paris(s.signale_le),
                                s.reponse.as_deref().map_or("en attente de réponse", libelle_reponse))}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// PPRE, tutorat et dispositif de l'élève, en lecture ; rien n'est affiché quand il n'y a rien.
#[component]
fn MonSuivi(eleve: Uuid) -> impl IntoView {
    let suivi = LocalResource::new(move || async move {
        let c = session::client();
        let ppre = c.inclusion_mon_ppre(eleve).await?;
        let tutorats = c.inclusion_mon_tutorat(eleve).await?;
        let dispositifs = c.inclusion_mon_dispositif(eleve).await?;
        Ok::<_, ent_web_api::ApiError>((ppre, tutorats, dispositifs))
    });
    view! {
        {move || match suivi.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
            Some(Ok((ppre, tutorats, dispositifs))) => view! {
                {(!ppre.is_empty()).then(|| view! {
                    <h2 class="vs-section-titre">"Objectifs de réussite (PPRE)"</h2>
                    <ul class="jvs-liste">
                        {ppre.into_iter().flat_map(|p| p.objectifs).filter(|o| !o.retire).map(|o| view! {
                            <li class="jvs-ligne">
                                {format!("{} (avant le {}){}", o.texte, date_longue(o.echeance),
                                    o.bilan.as_deref().map(|b| format!(" : {}", libelle_bilan_objectif(b).to_lowercase())).unwrap_or_default())}
                            </li>
                        }).collect_view()}
                    </ul>
                })}
                {(!tutorats.is_empty()).then(|| view! {
                    <h2 class="vs-section-titre">"Tutorat"</h2>
                    <ul class="jvs-liste">
                        {tutorats.into_iter().map(|t| view! {
                            <li class="jvs-ligne">
                                {format!("{}, depuis le {}{}, {} rencontre(s)", t.objectif, date_longue(t.du),
                                    t.au.map(|a| format!(" jusqu'au {}", date_longue(a))).unwrap_or_default(), t.rencontres.len())}
                            </li>
                        }).collect_view()}
                    </ul>
                })}
                {(!dispositifs.is_empty()).then(|| view! {
                    <h2 class="vs-section-titre">"Dispositif"</h2>
                    <ul class="jvs-liste">
                        {dispositifs.into_iter().map(|d| view! {
                            <li class="jvs-ligne">
                                {format!("{} depuis le {}{}{}", libelle_nature_dispositif(&d.nature), date_longue(d.du),
                                    d.au.map(|a| format!(" jusqu'au {}", date_longue(a))).unwrap_or_default(),
                                    if d.matieres.is_empty() { String::new() } else { format!(". En classe pour : {}", d.matieres.join(", ")) })}
                            </li>
                        }).collect_view()}
                    </ul>
                })}
            }.into_any(),
        }}
    }
}

#[derive(Clone)]
enum Reponse {
    Signature(Uuid, String),
    Transmission(Uuid, &'static str, String),
}

/// Ce que la famille (ou l'élève) doit signer ou accepter : aménagements d'examen et transmission à un autre
/// établissement. Rien n'est affiché quand il n'y a rien.
#[component]
fn MesReponses(eleve: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        let c = session::client();
        let examens = c.inclusion_mes_demandes_examen(eleve).await?;
        let liaisons = c.inclusion_mes_liaisons(eleve).await?;
        Ok::<_, ent_web_api::ApiError>((examens, liaisons))
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Signer et répondre engagent la famille : toujours une confirmation qui redit les mesures.
    let confirmer = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let choix = RwSignal::new(None::<Reponse>);
    let valider = move |(): ()| match choix.get_untracked() {
        Some(Reponse::Signature(id, e)) => ecriture.lancer(async move {
            session::client().inclusion_demande_signer(id, &e).await?;
            Ok("Demande signée.".to_string())
        }),
        Some(Reponse::Transmission(id, sens, e)) => ecriture.lancer(async move {
            session::client()
                .inclusion_liaison_repondre(id, sens, &e)
                .await?;
            Ok("Réponse enregistrée.".to_string())
        }),
        None => {}
    };
    let demander = move |texte: String, r: Reponse| {
        message.set(texte);
        choix.set(Some(r));
        confirmer.set(true);
    };
    view! {
        <ConfirmationDetaillee ouvert=confirmer id="inc-mes-reponse" titre="Confirmez votre réponse"
            message=message on_confirmer=Callback::new(valider)/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok((examens, liaisons))) => view! {
                {(!examens.is_empty()).then(|| view! {
                    <h2 class="vs-section-titre">"Aménagements d'examen"</h2>
                    <ul class="jvs-liste">
                        {examens.into_iter().map(|d| {
                            let (id, empreinte) = (d.id, d.empreinte.clone());
                            let mesures = d.mesures.iter().map(|m| m.libelle.clone()).collect::<Vec<_>>().join(" ; ");
                            let texte = format!("Vous signez la demande pour « {} » avec les aménagements suivants : {mesures}.", d.libelle);
                            view! {
                                <li class="jvs-ligne">
                                    <p>{format!("{} (dépôt avant le {}) : {}", d.libelle, date_longue(d.date_limite),
                                        mesures)}</p>
                                    <p class="texte-attenue">{libelle_statut_demande(&d.statut)}</p>
                                    {d.a_signer.then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| demander(texte.clone(), Reponse::Signature(id, empreinte.clone())))>"Signer la demande"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })}
                {(!liaisons.is_empty()).then(|| view! {
                    <h2 class="vs-section-titre">"Transmission à un autre établissement"</h2>
                    <ul class="jvs-liste">
                        {liaisons.into_iter().map(|l| {
                            let id = l.id;
                            let (a, b) = (l.empreinte.clone(), l.empreinte.clone());
                            let mesures = l.mesures_libelles.join(" ; ");
                            let quoi = format!("les mesures suivantes {} {} : {mesures}.", libelle_sens(&l.sens), l.correspondant);
                            let oui = format!("Vous acceptez la transmission de {quoi}");
                            let non = format!("Vous vous opposez à la transmission de {quoi}");
                            view! {
                                <li class="jvs-ligne">
                                    <p>{format!("Mesures {} {} : {}", libelle_sens(&l.sens), l.correspondant,
                                        mesures)}</p>
                                    <p class="texte-attenue">{libelle_statut_liaison(&l.statut)}</p>
                                    {l.a_repondre.then(|| view! {
                                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| demander(oui.clone(), Reponse::Transmission(id, "accord", a.clone())))>"J'accepte la transmission"</Bouton>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| demander(non.clone(), Reponse::Transmission(id, "opposition", b.clone())))>"Je m'y oppose"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })}
            }.into_any(),
        }}
    }
}
