//! **Fin de conservation, archives et fin de contrat** (socle 27, G6 à G8 et G10).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Ce qui est à traiter, les échéances | `/web/rgpd/conservation` | `conformite.lire` |
//! | Une relecture avant suppression | `/web/rgpd/conservation/lots/:id` | `conservation.lots.*`, `conservation.visa.saisir` |
//! | Ne pas supprimer | `/web/rgpd/gels` | `conservation.geler` |
//! | Réquisitions | `/web/rgpd/requisitions` | `conservation.requisition.gerer` |
//! | Versements aux archives | `/web/rgpd/archives` | archives |
//! | Fin de contrat | `/web/rgpd/fin-contrat` | `conservation.fin_contrat.preparer` ou `approuver` |
//!
//! Règles d'écran : des mots simples ; rien n'est supprimé sans relecture et confirmation ; les noms n'apparaissent
//! que là où ils servent à décider (R-RG32) ; le serveur reste juge de chaque geste.

mod archives;
mod commun;
mod fin_contrat;
mod gels;
mod lot;
pub mod modele;
mod requisitions;
mod retrait;

pub use archives::PageArchives;
pub use fin_contrat::PageFinContrat;
pub use gels::PageGels;
pub use lot::PageLotConservation;
pub use requisitions::PageRequisitions;

use ent_web_api::conservation_types::{
    ConservationCategorieDto, ConservationDto, LotDto, ProposerLotReq,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::majuscule;
use modele::{a_traiter, echeances_utiles, libelle_etat_lot, libelle_sort, lot_termine};
use retrait::Retrait;

#[component]
pub fn PageConservation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_cons_vue().await }
    });
    let lots = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_cons_lots().await }
    });
    let cree = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Fin de conservation"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Fin de conservation".to_string()
            sous_titre="Rien n'est supprimé sans relecture et confirmation.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || cree.get().map(|id| view! {
            <Alerte niveau=Niveau::Succes titre="La relecture est prête".to_string()>
                <p><a href=format!("/web/rgpd/conservation/lots/{id}")>"Ouvrir la relecture"</a></p>
            </Alerte>
        })}
        {move || match vue.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des fins de conservation…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/>
            }.into_any(),
            Some(Ok(v)) => view! { <Vue v=v ecriture=ecriture cree=cree/> }.into_any(),
        }}
        {move || match lots.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des relectures…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! { <Relectures lots=l/> }.into_any(),
        }}
        <Retrait ecriture=ecriture version=version/>
    }
}

#[component]
fn Vue(v: ConservationDto, ecriture: Ecriture, cree: RwSignal<Option<Uuid>>) -> impl IntoView {
    let droits = v.peut;
    let taches = a_traiter(&v.categories);
    let echeances = echeances_utiles(&v.echeances);
    let gels = if v.gels_a_revoir > 0 {
        format!(
            "Dossiers à ne pas supprimer : {}. À revoir : {}.",
            v.gels_ouverts, v.gels_a_revoir
        )
    } else {
        format!("Dossiers à ne pas supprimer : {}.", v.gels_ouverts)
    };
    let mettre_a_jour = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .rgpd_cons_mise_a_jour()
                .await
                .map(|_| "Liste mise à jour.".to_string())
        })
    });
    view! {
        {(v.categories_non_validees > 0).then(|| view! {
            <Alerte niveau=Niveau::Avertissement
                titre=format!("Durées pas encore validées : {}.", v.categories_non_validees)>
                <p><a href="/web/rgpd/durees">"Voir les durées"</a></p>
            </Alerte>
        })}
        <section class="classe-section" aria-labelledby="cons-maintenant">
            <h2 id="cons-maintenant">"À traiter maintenant"</h2>
            {if taches.is_empty() {
                view! { <EtatVide titre="Rien à traiter aujourd'hui"/> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {taches.into_iter().map(|c| view! {
                            <Tache c=c proposer=droits.proposer_lot ecriture=ecriture cree=cree/>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {droits.proposer_lot.then(|| view! {
                <div class="rgpd-carte__actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=mettre_a_jour>
                        "Mettre à jour maintenant"
                    </Bouton>
                </div>
            })}
        </section>
        <section class="classe-section" aria-labelledby="cons-gels">
            <h2 id="cons-gels">"Ne pas supprimer"</h2>
            <p>{gels}</p>
            <p><a href="/web/rgpd/gels">"Voir ces dossiers"</a></p>
        </section>
        <section class="classe-section" aria-labelledby="cons-echeances">
            <h2 id="cons-echeances">"Les douze prochains mois"</h2>
            {if echeances.is_empty() {
                view! { <p class="texte-attenue">"Aucune fin de conservation prévue."</p> }.into_any()
            } else {
                view! {
                    <ul>
                        {echeances.into_iter().map(|e| view! {
                            <li>{format!("{} : {}", majuscule(&e.libelle), e.nombre)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
        <details class="rgpd-carte">
            <summary>"Nombres par catégorie"</summary>
            <div class="ui-tableau-defile">
                <table class="ui-tableau">
                    <caption>"Dossiers par catégorie"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Catégorie"</th>
                            <th scope="col">"En cours"</th>
                            <th scope="col">"Gardés en retrait"</th>
                            <th scope="col">"À traiter"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {v.categories.into_iter().map(|c| view! {
                            <tr>
                                <th scope="row">{majuscule(&c.libelle)}</th>
                                <td>{c.actifs}</td>
                                <td>{c.intermediaires}</td>
                                <td>{c.a_traiter}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </details>
    }
}

#[component]
fn Tache(
    c: ConservationCategorieDto,
    proposer: bool,
    ecriture: Ecriture,
    cree: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    let code = StoredValue::new(c.code.clone());
    let accessible = format!("Préparer la relecture : {}", c.libelle);
    let preparer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let lot = session::client()
                .rgpd_cons_lot_proposer(&ProposerLotReq {
                    categorie: code.get_value(),
                })
                .await?;
            cree.set(Some(lot.id));
            Ok("La relecture est prête.".to_string())
        })
    });
    let action = match c.lot_ouvert {
        Some(id) => view! {
            <a class="ui-btn ui-btn--primaire" href=format!("/web/rgpd/conservation/lots/{id}")>
                "Continuer la relecture"
            </a>
        }
        .into_any(),
        None if proposer => view! {
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                libelle_accessible=accessible on_click=preparer>
                "Préparer la relecture"
            </Bouton>
        }
        .into_any(),
        None => view! { <span class="texte-attenue">"Une personne habilitée doit préparer la relecture."</span> }
            .into_any(),
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{majuscule(&c.libelle)}</span>
                <span class="ui-liste__detail">{format!("Dossiers à traiter : {}", c.a_traiter)}</span>
                <span class="ui-liste__detail">{c.effet}</span>
                {(!c.regle_validee).then(|| view! {
                    <span class="ui-liste__detail">"Cette durée n'est pas encore validée."</span>
                })}
            </div>
            <Badge libelle=libelle_sort(&c.sort) ton=TonEtat::Info/>
            {action}
        </li>
    }
}

fn ligne_relecture(l: LotDto) -> impl IntoView {
    let href = format!("/web/rgpd/conservation/lots/{}", l.id);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <a class="ui-liste__titre" href=href>{majuscule(&l.libelle)}</a>
                <span class="ui-liste__detail">{format!("Dossiers : {}", l.objets)}</span>
            </div>
            <Badge libelle=libelle_etat_lot(&l.etat) ton=TonEtat::Neutre/>
        </li>
    }
}

#[component]
fn Relectures(lots: Vec<LotDto>) -> impl IntoView {
    let (finies, ouvertes): (Vec<_>, Vec<_>) = lots.into_iter().partition(|l| lot_termine(&l.etat));
    view! {
        <section class="classe-section" aria-labelledby="cons-relectures">
            <h2 id="cons-relectures">"Relectures en cours"</h2>
            {if ouvertes.is_empty() {
                view! { <p class="texte-attenue">"Aucune relecture en cours."</p> }.into_any()
            } else {
                view! { <ul class="ui-liste">{ouvertes.into_iter().map(ligne_relecture).collect_view()}</ul> }
                    .into_any()
            }}
        </section>
        {(!finies.is_empty()).then(|| view! {
            <details class="rgpd-carte">
                <summary>"Relectures terminées ou annulées"</summary>
                <ul class="ui-liste">{finies.into_iter().map(ligne_relecture).collect_view()}</ul>
            </details>
        })}
    }
}
