//! Factures fournisseurs d'une sortie (comptabilité et direction ; le serveur refuse les autres et la section disparaît).

use ent_types::voyages::{FactureSortieDto, ReclassementDto, SortieDetailDto};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::budget::modele::euros;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle(f: &FactureSortieDto) -> String {
    format!(
        "{} · {} · {} · {}",
        f.numero,
        f.fournisseur,
        f.reference_fournisseur,
        euros(f.ttc_centimes)
    )
}

#[component]
pub fn FacturesSortie(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let close = d.sortie.etat == "close";
    (d.sortie.etat != "brouillon").then(move || {
        let factures = LocalResource::new(move || async move { session::client().voyage_factures(id).await });
        let choix = RwSignal::new(String::new());
        let proposition = RwSignal::new(None::<(uuid::Uuid, ReclassementDto)>);
        // La proposition ne change rien : la lire sans recharger la page, sinon elle disparaît aussitôt.
        let lecture = Ecriture::nouveau(Callback::new(|_| {}));
        view! {
            {move || match factures.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des factures…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| factures.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une facture".to_string()))
                        .chain(v.disponibles.iter().map(|f| (f.id.to_string(), libelle(f))))
                        .collect();
                    let libres = !v.disponibles.is_empty();
                    view! {
                        <section aria-labelledby="voy-factures">
                            <h2 id="voy-factures" class="vs-section-titre">"Factures fournisseurs"</h2>
                            {if v.rattachees.is_empty() {
                                view! { <p class="texte-attenue">"Aucune facture rattachée à cette sortie."</p> }.into_any()
                            } else {
                                view! {
                                    <ul>
                                        {v.rattachees.into_iter().map(|f| {
                                            let fid = f.id;
                                            let retirable = !close && !f.imputee && !f.reclassee;
                                            view! {
                                                <li>
                                                    {libelle(&f)}
                                                    {f.imputee.then_some(" · imputée au séjour")}
                                                    {f.reclassee.then_some(" · reclassement au séjour saisi")}
                                                    {f.reclassable.then(|| view! {
                                                        " " <Bouton variante=Variante::Secondaire en_cours=lecture.en_cours on_click=Callback::new(move |_| {
                                                            lecture.lancer(async move {
                                                                let r = session::client().voyage_facture_reclasser(id, fid, false).await?;
                                                                proposition.set(Some((fid, r)));
                                                                Ok("Vérifiez le reclassement proposé, puis confirmez.".to_string())
                                                            })
                                                        })>"Proposer un reclassement"</Bouton>
                                                    })}
                                                    {retirable.then(|| view! {
                                                        " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                            ecriture.lancer(async move {
                                                                session::client().voyage_facture_retirer(id, fid).await?;
                                                                factures.refetch();
                                                                Ok("Facture retirée.".to_string())
                                                            })
                                                        })>"Retirer"</Bouton>
                                                    })}
                                                </li>
                                            }
                                        }).collect_view()}
                                    </ul>
                                    <p><strong>{format!("Total des factures : {}", euros(v.total_centimes))}</strong></p>
                                }.into_any()
                            }}
                            <RetourEcriture ecriture=lecture/>
                            {move || proposition.get().map(|(fid, r)| view! {
                                <div class="ui-carte">
                                    <p><strong>{format!("Écriture proposée pour la facture {}", r.facture_numero)}</strong></p>
                                    <ul>
                                        {r.lignes.iter().map(|l| view! {
                                            <li>{format!("Compte {} : {} portés au séjour, même compte en contrepartie", l.compte_numero, euros(l.montant_centimes))}</li>
                                        }).collect_view()}
                                    </ul>
                                    <p class="texte-attenue">"L'écriture est créée en brouillard : la comptabilité la relit et la valide."</p>
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().voyage_facture_reclasser(id, fid, true).await?;
                                            proposition.set(None);
                                            factures.refetch();
                                            Ok("Écriture de reclassement créée en brouillard.".to_string())
                                        })
                                    })>"Créer l'écriture"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| proposition.set(None))>"Annuler"</Bouton>
                                </div>
                            })}
                            <div class="voy-actions">
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().voyage_dossier_comptable(id).await?;
                                        Ok("Dossier comptable déposé dans les documents de la sortie.".to_string())
                                    })
                                })>"Déposer le dossier comptable (PDF)"</Bouton>
                            </div>
                            {libres.then(|| view! {
                                <Selection id="voy-facture-choix" libelle="Rattacher une facture" valeur=choix options=options.clone()/>
                                <div class="voy-actions">
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let Ok(fid) = choix.get_untracked().parse::<uuid::Uuid>() else { return };
                                        ecriture.lancer(async move {
                                            session::client().voyage_facture_rattacher(id, fid).await?;
                                            choix.set(String::new());
                                            factures.refetch();
                                            Ok("Facture rattachée à la sortie.".to_string())
                                        })
                                    })>"Rattacher"</Bouton>
                                </div>
                            })}
                        </section>
                    }.into_any()
                }
            }}
        }
    })
}
