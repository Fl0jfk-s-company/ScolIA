//! Côté emprunteur : « Mes prêts du CDI » (prolonger, annuler une réservation) pour tout compte, et la vue de la famille
//! (nombres et prochaine échéance, jamais un titre, R-CDI3).

use super::infos::InfosCdi;
use ent_types::cdi_lieu::{PlaceCdiDto, ReserverPlaceDto};
use ent_web_api::{ApiError, Enfant};
use ent_web_ui::{Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::manuels_suivi::ManuelsEleve;
use super::modele::{ligne_pret, ligne_reservation, phrase_famille};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const CDI_FERME: &str = "Le CDI n'est pas encore ouvert dans votre établissement.";

#[component]
pub fn PageMesPretsCdi() -> impl IntoView {
    view! {
        <Title text="Mes prêts du CDI"/>
        <EnTetePage
            surtitre="CDI".to_string()
            titre="Mes prêts du CDI".to_string()
            sous_titre="Les documents que j'ai empruntés et mes réservations.".to_string()
        />
        <p><a href="/web/cdi/portail">"Portail du CDI : sélections, avis, listes, suggestions et projets"</a></p>
        <MesPrets/>
        <MaPlace/>
        <ManuelsEleve/>
        <InfosCdi/>
    }
}

/// CDI-195, 196 : l'élève réserve sa place ; les autres comptes ne voient rien.
#[component]
fn MaPlace() -> impl IntoView {
    let places = LocalResource::new(|| async { session::client().cdi_mes_places().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| places.refetch()));
    view! {
        {move || match places.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section aria-labelledby="cdi-ma-place">
                    <h2 id="cdi-ma-place" class="vs-section-titre">"Réserver ma place au CDI"</h2>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! { <LignePlace p=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn LignePlace(p: PlaceCdiDto, ecriture: Ecriture) -> impl IntoView {
    let quand = format!(
        "{} de {} à {}",
        super::modele::date_fr(p.jour),
        p.debut.format("%H:%M"),
        p.fin.format("%H:%M")
    );
    let d = ReserverPlaceDto {
        jour: p.jour,
        debut: p.debut,
        fin: p.fin,
    };
    let action = if let Some(id) = p.ma_venue {
        view! {
            <span>"Réservé"</span>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cdi_annuler_place(id).await?;
                    Ok("Réservation annulée.".to_string())
                })
            })>"Annuler"</Bouton>
        }
        .into_any()
    } else if let Some(motif) = p.empechement {
        view! { <span class="texte-attenue">{motif}</span> }.into_any()
    } else {
        view! {
            <span class="texte-attenue">{format!("{} place(s)", p.restantes)}</span>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let d = d.clone();
                ecriture.lancer(async move {
                    session::client().cdi_reserver_place(&d).await?;
                    Ok("Place réservée.".to_string())
                })
            })>"Réserver"</Bouton>
        }
        .into_any()
    };
    view! { <li class="voy-ligne"><span>{quand}</span>{action}</li> }
}

#[component]
pub fn MesPrets() -> impl IntoView {
    let mes = LocalResource::new(|| async { session::client().cdi_mes_prets().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| mes.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match mes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos prêts…"/> }.into_any(),
            // Seul conflit possible à la lecture : l'établissement n'a pas ouvert le CDI.
            Some(Err(ApiError::Conflit(_))) => view! { <p class="texte-attenue">{CDI_FERME}</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(m)) => view! {
                <section aria-labelledby="cdi-mes-prets">
                    <h2 id="cdi-mes-prets" class="vs-section-titre">"Mes emprunts"</h2>
                    {if m.prets.is_empty() {
                        view! { <EtatVide titre="Aucun emprunt en cours" message="Les documents que vous emprunterez au comptoir du CDI apparaîtront ici."/> }.into_any()
                    } else {
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {m.prets.into_iter().map(|p| {
                                    let (id, texte) = (p.id, ligne_pret(&p));
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{texte}</span>
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    let r = session::client().cdi_prolonger_mon_pret(id).await?;
                                                    Ok(format!("Prêt prolongé jusqu'au {}.", super::modele::date_fr(r.echeance)))
                                                })
                                            })>"Prolonger"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </section>
                <section aria-labelledby="cdi-mes-reservations">
                    <h2 id="cdi-mes-reservations" class="vs-section-titre">"Mes réservations"</h2>
                    {if m.reservations.is_empty() {
                        view! { <p class="texte-attenue">"Aucune réservation."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="voy-liste voy-liste--simple">
                                {m.reservations.into_iter().map(|r| {
                                    let (id, texte) = (r.id, ligne_reservation(&r));
                                    view! {
                                        <li class="voy-ligne">
                                            <span>{texte}</span>
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().cdi_annuler_reservation(id).await?;
                                                    Ok("Réservation annulée.".to_string())
                                                })
                                            })>"Annuler"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
pub fn PageCdiFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        <Title text="CDI de mon enfant"/>
        <EnTetePage
            surtitre="Famille".to_string()
            titre="CDI de mon enfant".to_string()
            sous_titre="Le nombre de documents empruntés et le prochain retour attendu.".to_string()
        />
        {move || match enfants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|e| view! { <EnfantCdi e=e/> }).collect_view()}
                </ul>
                <p class="texte-attenue">
                    "Pour sa vie privée, le titre des documents empruntés par votre enfant n'est pas affiché, sauf, avant 15 ans, après un long retard."
                </p>
            }.into_any(),
        }}
    }
}

#[component]
fn DemandeTitres(enfant: Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client().cdi_demander_titres(enfant).await
                    .map(|()| "Demande envoyée au documentaliste, qui vous répondra par la messagerie.".to_string())
            });
        })>"Demander les titres au documentaliste"</Bouton>
    }
}

#[component]
fn EnfantCdi(e: Enfant) -> impl IntoView {
    let id: Uuid = e.id;
    let nom = format!("{} {}", e.prenom, e.nom);
    let prets =
        LocalResource::new(move || async move { session::client().cdi_prets_enfant(id).await });
    let retards =
        LocalResource::new(move || async move { session::client().cdi_titres_en_retard(id).await });
    view! {
        <li class="voy-ligne">
            <strong>{nom}</strong>
            {move || match prets.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Conflit(_))) => view! { <span class="texte-attenue">{CDI_FERME}</span> }.into_any(),
                Some(Err(err)) => view! { <ErreurChargement erreur=err on_reessayer=Callback::new(move |_| prets.refetch())/> }.into_any(),
                Some(Ok(p)) => view! {
                    <span>{phrase_famille(&p)}</span>
                    {(p.en_cours > 0).then(|| view! { <DemandeTitres enfant=id/> })}
                }.into_any(),
            }}
            {move || match retards.get() {
                Some(Ok(l)) if !l.is_empty() => view! { <p>{format!("En retard depuis plus de trois semaines : {}", l.join(", "))}</p> }.into_any(),
                _ => ().into_any(),
            }}
            <ManuelsEleve enfant=id/>
        </li>
    }
}
