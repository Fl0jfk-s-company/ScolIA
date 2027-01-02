//! **Gestes de rentrée** (socle 41, lot I8) : reconduire les internes de l'an dernier, proposer puis accepter une
//! répartition par chambre, clore l'année. Page `/web/internat/rentree/gestes`.
//!
//! Chaque geste demande une confirmation avant de partir (aucune reconduction tacite, S-4116 ; une clôture ne se défait
//! pas). La répartition proposée ne retient rien tant qu'une chambre n'est pas acceptée. Le serveur décide des droits et
//! refuse un geste sans confirmation ; l'écran ne calcule rien.

use ent_types::internat_rentree::{
    ClotureSaisieDto, ReconductionSaisieDto, RepartitionDemandeDto, RepartitionDto,
};
use ent_web_ui::{Bouton, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::confirme::BoutonConfirme;
use super::modele_demandes::{acceptation, message_cloture_annee, nom_eleve, resume_chambre};

#[component]
pub fn PageGestesRentree() -> impl IntoView {
    let annees = LocalResource::new(move || async move { session::client().annees_statut().await });
    view! {
        <Title text="Internat : gestes de rentrée"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Gestes de rentrée".to_string()
            sous_titre="Reconduire, répartir, clore l'année. Chaque geste demande une confirmation.".to_string()
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune année scolaire n'est déclarée."</p> }.into_any(),
            Some(Ok(l)) => {
                let defaut = l.iter().find(|a| a.courante).or(l.first()).map(|a| a.id.to_string()).unwrap_or_default();
                let choix = RwSignal::new(defaut);
                let options: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect();
                view! {
                    <Selection id="ge-annee" libelle="Année" valeur=choix options=options/>
                    {move || match Uuid::parse_str(&choix.get()) {
                        Ok(id) => view! {
                            <Reconductions annee_id=id/>
                            <VoeuxEtSeparations annee_id=id/>
                            <Repartition annee_id=id/>
                            <Cloture annee_id=id/>
                        }.into_any(),
                        Err(_) => view! { <p class="texte-attenue">"Choisissez une année."</p> }.into_any(),
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Reconductions(annee_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let r = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_reconductibles(annee_id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="classe-section" aria-labelledby="ge-rec">
            <h2 id="ge-rec">"Reconductions"</h2>
            <p class="texte-attenue">"Un interne de l'an dernier n'est jamais reconduit tacitement : chaque reconduction se confirme."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match r.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun interne à reconduire."</p> }.into_any(),
                Some(Ok(l)) => {
                    // Les cas simples (lit libre) se confirment en un seul geste ; les autres restent un par un.
                    let simples: Vec<Uuid> = l.iter().filter(|x| x.lit_libre).map(|x| x.eleve_id).collect();
                    let nb = simples.len();
                    view! {
                    {(nb > 1).then(|| view! {
                        <BoutonConfirme id="ge-rec-tous".to_string() libelle="Reconduire tous les lits libres" titre="Reconduire les internes"
                            message=format!("Reconduire {nb} internes dans leur lit de l'an dernier ?")
                            desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_confirmer=Callback::new(move |_| {
                                let simples = simples.clone();
                                ecriture.lancer(async move {
                                    let mut faits = 0;
                                    for eleve_id in simples {
                                        let saisie = ReconductionSaisieDto { annee_id, eleve_id, confirmer: true, besoin_accessibilite: false };
                                        if session::client().internat_reconduire(&saisie).await.is_ok() {
                                            faits += 1;
                                        }
                                    }
                                    Ok(format!("{faits} interne(s) reconduit(s) sur {nb}."))
                                });
                            })/>
                    })}
                    <ul class="ui-liste">
                        {l.into_iter().map(|x| {
                            let nom = nom_eleve(&x.prenom, &x.nom, false);
                            let eleve_id = x.eleve_id;
                            let lit = x.lit_numero.map(|n| format!(", lit {n}")).unwrap_or_default();
                            let libre = x.lit_libre;
                            let message = format!("Reconduire {nom} dans la chambre {} ?", x.chambre_code);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom}</span>
                                        <span class="ui-liste__detail">{format!("Chambre {}{lit}", x.chambre_code)}</span>
                                        {(!libre).then(|| view! { <span class="ui-liste__detail">"Son lit n'est plus libre : le serveur le dira."</span> })}
                                    </div>
                                    <div class="ui-liste__actions">
                                        <BoutonConfirme id=format!("ge-rec-{eleve_id}") libelle="Reconduire" titre="Reconduire un interne"
                                            message=message desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_confirmer=Callback::new(move |_| {
                                                let saisie = ReconductionSaisieDto { annee_id, eleve_id, confirmer: true, besoin_accessibilite: false };
                                                ecriture.lancer(async move {
                                                    session::client().internat_reconduire(&saisie).await?;
                                                    Ok("Interne reconduit.".to_string())
                                                });
                                            })/>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Repartition(annee_id: Uuid) -> impl IntoView {
    let proposition = RwSignal::new(None::<RepartitionDto>);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let proposer = Ecriture::nouveau(Callback::new(|_| {}));
    let lancer = move |_| {
        let demande = RepartitionDemandeDto {
            annee_id,
            besoin_accessibilite: Vec::new(),
        };
        proposer.lancer(async move {
            let r = session::client().internat_repartition(&demande).await?;
            let n = r.chambres.len();
            proposition.set(Some(r));
            Ok(format!("Répartition proposée : {n} chambre(s). Rien n'est retenu tant qu'une chambre n'est pas acceptée."))
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="ge-rep">
            <h2 id="ge-rep">"Répartition proposée"</h2>
            <p class="texte-attenue">"Une proposition ne retient rien : chaque chambre se valide séparément."</p>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || proposer.en_cours.get())
                on_click=Callback::new(lancer)>
                "Proposer une répartition"
            </Bouton>
            <RetourEcriture ecriture=proposer/>
            <RetourEcriture ecriture=ecriture/>
            {move || proposition.get().map(|p| {
                let souhaits = format!("{} vœu(x) mutuel(s) satisfait(s) sur {}.", p.voeux_mutuels_satisfaits, p.voeux_mutuels);
                view! {
                    <p class="texte-attenue">{souhaits}</p>
                    <ul class="ui-liste">
                        {p.chambres.iter().map(|c| {
                            let a = acceptation(annee_id, c);
                            let chambre_id = c.chambre_id;
                            let resume = resume_chambre(c);
                            let message = format!("Accepter la répartition de la chambre {} ({} interne(s)) ?", c.chambre_code, c.places.len());
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{resume}</span>
                                        {c.places.iter().map(|pl| view! {
                                            <span class="ui-liste__detail">
                                                {format!("Lit {} : {}{}", pl.lit_numero, nom_eleve(&pl.prenom, &pl.nom, false),
                                                    if pl.raisons.is_empty() { String::new() } else { format!(" ({})", pl.raisons.join(", ")) })}
                                            </span>
                                        }).collect_view()}
                                    </div>
                                    <div class="ui-liste__actions">
                                        <BoutonConfirme id=format!("ge-rep-{chambre_id}") libelle="Accepter cette chambre"
                                            titre="Accepter une chambre" message=message
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_confirmer=Callback::new(move |_| {
                                                let a = a.clone();
                                                ecriture.lancer(async move {
                                                    let r = session::client().internat_accepter_chambre(chambre_id, &a).await?;
                                                    Ok(format!("Chambre acceptée : {} affectation(s).", r.len()))
                                                });
                                            })/>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    {(!p.non_places.is_empty()).then(|| view! {
                        <h3>"Internes non placés"</h3>
                        <ul class="ui-liste">
                            {p.non_places.iter().map(|n| view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom_eleve(&n.prenom, &n.nom, false)}</span>
                                        <span class="ui-liste__detail">{n.raison.clone()}</span>
                                    </div>
                                </li>
                            }).collect_view()}
                        </ul>
                    })}
                }
            })}
        </section>
    }
}

#[component]
fn Cloture(annee_id: Uuid) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <section class="classe-section" aria-labelledby="ge-clo">
            <h2 id="ge-clo">"Clôture de l'année"</h2>
            <p class="texte-attenue">"La clôture termine les affectations de l'année. Elle ne se défait pas."</p>
            <BoutonConfirme id="ge-cloture" libelle="Clore l'année" danger=true titre="Clore l'année de l'internat"
                message="Les affectations de l'année seront terminées. Cette clôture ne se défait pas. Continuer ?"
                desactive=Signal::derive(move || ecriture.en_cours.get())
                on_confirmer=Callback::new(move |_| {
                    let saisie = ClotureSaisieDto { annee_id, confirmer: true };
                    ecriture.lancer(async move {
                        let r = session::client().internat_cloturer_annee(&saisie).await?;
                        Ok(message_cloture_annee(&r))
                    });
                })/>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Vœux de cohabitation (lecture) et séparations demandées. Le serveur ne rend les vœux qu'au responsable de l'internat ;
/// les séparations n'ont jamais de motif à l'écran.
#[component]
fn VoeuxEtSeparations(annee_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let noms = LocalResource::new(move || async move {
        session::client()
            .internat_reconductibles(annee_id)
            .await
            .unwrap_or_default()
    });
    let voeux = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_voeux(annee_id).await }
    });
    let seps = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_separations(annee_id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nom_de = move |id: Uuid| {
        noms.get()
            .and_then(|l| l.into_iter().find(|r| r.eleve_id == id))
            .map(|r| nom_eleve(&r.prenom, &r.nom, false))
            .unwrap_or_else(|| "Élève".to_string())
    };
    view! {
        <section class="classe-section" aria-labelledby="ge-voeux">
            <h2 id="ge-voeux">"Vœux de cohabitation et séparations"</h2>
            {move || match voeux.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des vœux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| voeux.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun vœu saisi pour cette année."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|v| view! {
                            <li>{format!("{} souhaite être avec {} (choix {}){}", nom_de(v.eleve_id), nom_de(v.avec_eleve_id), v.rang, if v.mutuel { " : réciproque" } else { "" })}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Séparations demandées"</h3>
            {move || match seps.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| seps.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune séparation demandée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            view! {
                                <li>
                                    {format!("{} et {} ne sont pas logés ensemble. ", nom_de(s.eleve_a_id), nom_de(s.eleve_b_id))}
                                    <BoutonConfirme id=format!("ge-sep-{id}") libelle="Retirer" titre="Retirer la séparation"
                                        message="La répartition pourra de nouveau loger ces deux élèves ensemble. Continuer ?"
                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                        on_confirmer=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().internat_retirer_separation(id).await?;
                                                Ok("Séparation retirée.".to_string())
                                            });
                                        })/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}
