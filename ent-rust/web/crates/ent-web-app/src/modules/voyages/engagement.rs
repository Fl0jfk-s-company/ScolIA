//! Engagement des familles, dans leur espace : « Sorties à signer » (titulaire) et panneau de
//! l'organisateur (aperçu, envoi confirmé, suivi, révocation). Aucune règle ici : le serveur décide
//! de qui est invité, de ce qui est signable et du droit de gérer.

use crate::modules::internat::confirme::BoutonConfirme;
use ent_types::voyages::EngagementFamilleDto;
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Badge, Bouton, EtatVide, Niveau, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::periode;
use super::modele_engagement::{a_signer, libelle_decision, phrases_apercu, resume_suivi};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Côté famille : mes sorties à signer pour chaque enfant.
#[component]
pub fn SortiesASigner() -> impl IntoView {
    let l = LocalResource::new(|| async { session::client().voyages_engagements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| l.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match l.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des sorties à signer…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| l.refetch())/> }.into_any(),
            Some(Ok(v)) if v.is_empty() => ().into_any(),
            Some(Ok(v)) => {
                let n = a_signer(&v);
                view! {
                    <section aria-labelledby="voy-asigner">
                        <h2 id="voy-asigner" class="vs-section-titre">
                            {if n == 0 { "Sorties signées".to_string() } else { format!("Sorties à signer ({n})") }}
                        </h2>
                        <ul class="voy-liste">
                            {v.into_iter().map(|e| view! { <CarteEngagement e=e ecriture=ecriture relire=Callback::new(move |_| l.refetch())/> }).collect_view()}
                        </ul>
                        <div class="voy-actions">
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    let r = session::client().voyages_messages_marquer_lus().await?;
                                    Ok(format!("{} message(s) de séjour marqué(s) comme lu(s).", r.marques))
                                }))>"Tout marquer comme lu"</Bouton>
                        </div>
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn CarteEngagement(
    e: EngagementFamilleDto,
    ecriture: Ecriture,
    relire: Callback<()>,
) -> impl IntoView {
    let (sid, pid) = (e.sortie_id, e.participant_id);
    let prix = e.prix_centimes;
    let signer = move |decision: &'static str, retour: &'static str| {
        ecriture.lancer(async move {
            let r = session::client()
                .voyage_engagement_signer(sid, pid, decision, prix)
                .await;
            if matches!(r, Err(ApiError::Conflit(_))) {
                // La sortie a changé depuis l'affichage : la carte se relit, le message dit pourquoi.
                let _ = relire.try_run(());
            }
            r.map(|_| retour.to_string())
        })
    };
    let ics_erreur = RwSignal::new(None::<String>);
    let opposition = RwSignal::new(false);
    let ton = match e.decision.as_deref() {
        Some("accepte") => TonEtat::Ok,
        Some("refuse") => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    };
    let signable = e.signable && e.decision.is_none();
    view! {
        <li class="voy-carte">
            <div class="voy-carte__tete">
                <strong class="voy-carte__titre">{e.titre.clone()}</strong>
                <Badge libelle=libelle_decision(&e) ton=ton/>
            </div>
            <p class="voy-carte__detail">{format!("Pour {}", e.enfant_prenom)}</p>
            <p class="voy-carte__detail">{periode(e.debut, e.fin)}</p>
            {e.destination_libelle.clone().map(|d| view! { <p class="voy-carte__detail">{d}</p> })}
            {e.point_rendez_vous.clone().map(|r| view! { <p class="voy-carte__detail">{format!("Rendez-vous : {r}")}</p> })}
            {e.prix_centimes.map(|c| view! { <p class="voy-carte__detail"><strong>{format!("Participation : {} par élève", super::budget::modele::euros(c))}</strong></p> })}
            {e.paiement_modalites.clone().map(|m| view! { <p class="voy-carte__detail">{format!("Paiement : {m}")}</p> })}
            <div class="voy-actions">
                {signable.then(|| view! {
                    {if e.inscriptions_closes {
                        view! { <p class="voy-note">"Inscriptions closes : pour accepter, adressez-vous au secrétariat."</p> }.into_any()
                    } else {
                        view! {
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                                libelle_accessible=format!("Accepter pour {}", e.enfant_prenom)
                                on_click=Callback::new(move |_| signer("accepte", "Votre accord est enregistré."))>"J'accepte"</Bouton>
                        }.into_any()
                    }}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        libelle_accessible=format!("Refuser pour {}", e.enfant_prenom)
                        on_click=Callback::new(move |_| signer("refuse", "Votre refus est enregistré."))>"Je refuse"</Bouton>
                })}
                <Bouton variante=Variante::Discret
                    on_click=Callback::new(move |_| {
                        leptos::task::spawn_local(async move {
                            match session::client().voyage_engagement_ics(sid, pid).await {
                                Ok(o) => {
                                    if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement("sortie.ics", "text/calendar", &o) {
                                        ics_erreur.set(Some(m));
                                    }
                                }
                                Err(err) => ics_erreur.set(Some(err.message_utilisateur())),
                            }
                        });
                    })>"Ajouter à mon agenda"</Bouton>
                {e.decision.is_some().then(|| view! {
                    <Bouton variante=Variante::Discret
                        on_click=Callback::new(move |_| {
                            leptos::task::spawn_local(async move {
                                match session::client().voyage_engagement_pdf(sid, pid).await {
                                    Ok(o) => {
                                        if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement("engagement.pdf", "application/pdf", &o) {
                                            ics_erreur.set(Some(m));
                                        }
                                    }
                                    Err(err) => ics_erreur.set(Some(err.message_utilisateur())),
                                }
                            });
                        })>"Télécharger ma réponse (PDF)"</Bouton>
                })}
            </div>
            {move || ics_erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {signable.then(|| view! {
                <div class="voy-opposition">
                    {move || if opposition.get() {
                        view! {
                            <p class="voy-note">"Votre opposition bloque l'inscription de votre enfant jusqu'à la décision de la direction. L'autre responsable n'est pas prévenu de votre position."</p>
                            <div class="voy-actions">
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                    libelle_accessible=format!("Confirmer mon opposition pour {}", e.enfant_prenom)
                                    on_click=Callback::new(move |_| {
                                        opposition.set(false);
                                        ecriture.lancer(async move {
                                            session::client().voyage_engagement_opposer(sid, pid).await?;
                                            Ok("Votre opposition est transmise à la direction.".to_string())
                                        })
                                    })>"Confirmer mon opposition"</Bouton>
                                <Bouton variante=Variante::Discret
                                    on_click=Callback::new(move |_| opposition.set(false))>"Annuler"</Bouton>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <Bouton variante=Variante::Discret
                                libelle_accessible=format!("Je m'oppose à cette sortie pour {}", e.enfant_prenom)
                                on_click=Callback::new(move |_| opposition.set(true))>"Je m'oppose à cette sortie"</Bouton>
                        }.into_any()
                    }}
                </div>
            })}
        </li>
    }
}

/// Côté organisateur : aperçu, envoi confirmé, suivi, révocation.
#[component]
pub fn PanneauEngagement(id: Uuid) -> impl IntoView {
    let suivi =
        LocalResource::new(
            move || async move { session::client().voyage_engagement_suivi(id).await },
        );
    let apercu =
        LocalResource::new(
            move || async move { session::client().voyage_engagement_apercu(id).await },
        );
    let recharger = Callback::new(move |_| {
        suivi.refetch();
        apercu.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <section aria-labelledby="voy-engagement">
            <h2 id="voy-engagement" class="vs-section-titre">"Engagement des familles"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match apercu.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'aperçu…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                Some(Ok(a)) => { let prevues = a.a_emettre; view! {
                    <ul>{phrases_apercu(&a).into_iter().map(|p| view! { <li>{p}</li> }).collect_view()}</ul>
                    <div class="voy-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                // La réponse décrit l'état d'après l'envoi : le compte est celui annoncé avant.
                                session::client().voyage_engagement_envoyer(id, true).await?;
                                Ok(format!("{prevues} invitation(s) envoyée(s)."))
                            }))>"Envoyer les invitations"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                if session::client().voyage_inscriptions_etat(id).await?.closes {
                                    session::client().voyage_inscriptions_rouvrir(id).await?;
                                    Ok("Inscriptions rouvertes.".to_string())
                                } else {
                                    session::client().voyage_inscriptions_cloturer(id).await?;
                                    Ok("Inscriptions closes.".to_string())
                                }
                            }))>{if a.inscriptions_closes { "Rouvrir les inscriptions" } else { "Clôturer les inscriptions" }}</Bouton>
                        {a.inscriptions_closes.then(|| view! {
                            <BoutonConfirme id="voy-compta" libelle="Prévenir la comptabilité" titre="Prévenir la comptabilité"
                                message="Un message avec le nombre d'inscrits et d'autorisations reçues part à la comptabilité. Continuer ?"
                                desactive=ecriture.en_cours
                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                    let n = session::client().voyage_prevenir_compta(id).await?;
                                    Ok(format!("Comptabilité prévenue ({n} compte(s))."))
                                }))/>
                        })}
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().voyage_liste_officielle_pdf(id).await?;
                                Ok("Liste officielle rendue en PDF (voir les documents de la sortie).".to_string())
                            }))>"Rendre la liste officielle en PDF"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client().voyage_engagement_revoquer(id, None).await?;
                                Ok(format!("{} invitation(s) révoquée(s).", r.revoquees))
                            }))>"Révoquer toutes les invitations"</Bouton>
                    </div>
                }.into_any() },
            }}
            {move || match suivi.get() {
                None => ().into_any(),
                Some(Err(_)) => ().into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Le suivi apparaît dès que des élèves sont inscrits."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|x| {
                            let pid = x.participant_id;
                            let nom = format!("{} {}", x.prenom, x.nom);
                            view! {
                                <li class="voy-ligne">
                                    <span>{nom.clone()}" · "{resume_suivi(&x)}</span>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                        libelle_accessible=format!("Révoquer les invitations de {nom}")
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().voyage_engagement_revoquer(id, Some(pid)).await?;
                                            Ok("Invitations révoquées.".to_string())
                                        }))>"Révoquer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
