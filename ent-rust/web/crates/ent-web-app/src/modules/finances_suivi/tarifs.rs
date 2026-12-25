//! Tarifs d'un élève (raison du tarif retenu, correction à la main) et tarifs changés après émission (complément ou avoir
//! préparé en brouillon).

use ent_web_api::types_finances_auto::{EcartChoisi, RegularisationsBody, TarifForceBody};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EtatVide, Niveau, Squelette, Taille, TonEtat,
    Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn TarifsEleve() -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let demande = RwSignal::new(String::new());
    let trouves = LocalResource::new(move || {
        let q = demande.get();
        async move {
            if q.trim().len() < 2 {
                return Ok(Vec::new());
            }
            session::client().messagerie_chercher_eleves(&q).await
        }
    });
    view! {
        <ChampTexte id="tarif-eleve-recherche" libelle="Nom de l'élève" valeur=recherche/>
        <ChampTexte id="tarif-eleve-annee" libelle="Année (ex. 2026-2027)" valeur=annee/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            choisi.set(None);
            demande.set(recherche.get_untracked());
        })>"Chercher"</Bouton>
        {move || match trouves.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| trouves.refetch())/> }.into_any(),
            Some(Ok(l)) if choisi.get().is_none() => l.into_iter().map(|e| {
                let nom = format!("{} {}", e.prenom, e.nom);
                let libelle = match &e.classe { Some(c) => format!("{nom} ({c})"), None => nom.clone() };
                let id = e.id;
                view! {
                    <p><Bouton taille=Taille::Compacte variante=Variante::Discret
                        on_click=Callback::new(move |_| choisi.set(Some((id, nom.clone()))))>{libelle}</Bouton></p>
                }
            }).collect_view().into_any(),
            _ => ().into_any(),
        }}
        {move || choisi.get().map(|(eleve, nom)| view! { <Retenus eleve=eleve nom=nom annee=annee.get()/> })}
    }
}

#[component]
fn Retenus(eleve: Uuid, nom: String, annee: String) -> impl IntoView {
    let an = StoredValue::new(annee);
    let liste = LocalResource::new(move || async move {
        session::client()
            .fauto_tarifs_retenus(eleve, &an.get_value())
            .await
    });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    view! {
        <h2>{format!("Tarifs de {nom}")}</h2>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="force-montant" libelle="Nouveau montant annuel (€)" valeur=montant inputmode="decimal"/>
        <ChampTexte id="force-motif" libelle="Motif de la correction (interne)" valeur=motif/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Calcul des tarifs…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun tarif" message="Aucun article ne concerne cet élève pour cette année."/> }.into_any(),
            Some(Ok(l)) => view! {
                <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Tarifs retenus"</caption>
                    <thead><tr><th scope="col">"Article"</th><th scope="col">"Par an"</th><th scope="col">"Pourquoi"</th><th scope="col">"Correction"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|t| {
                            let article_id = t.article_id;
                            let forcage = t.forcage_id;
                            view! {
                                <tr>
                                    <th scope="row">{t.article.clone()}</th>
                                    <td class="fin-nombre">{t.montant_annuel_centimes.map(euros).unwrap_or_else(|| "—".to_string())}</td>
                                    <td>{t.raison.clone()}</td>
                                    <td>
                                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                            let Ok(m) = centimes_depuis_saisie(&montant.get_untracked()) else {
                                                ecriture.erreur.set(Some("Saisissez le nouveau montant ci-dessus.".into()));
                                                return;
                                            };
                                            let body = TarifForceBody {
                                                annee_scolaire: an.get_value(),
                                                eleve_id: eleve,
                                                article_id,
                                                montant_annuel_centimes: m,
                                                motif: motif.get_untracked(),
                                            };
                                            ecriture.lancer(async move {
                                                session::client().fauto_forcer_tarif(&body).await?;
                                                Ok("Tarif corrigé ; les brouillons sont recalculés.".to_string())
                                            });
                                        })>"Appliquer le montant"</Bouton>
                                        {forcage.map(|id| view! {
                                            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().fauto_retirer_forcage(id).await?;
                                                    Ok("Retour au tarif de la grille.".to_string())
                                                });
                                            })>"Revenir à la grille"</Bouton>
                                        })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table></div>
            }.into_any(),
        }}
    }
}

#[component]
pub(super) fn Ecarts() -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let demandee = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let a = demandee.get();
        async move {
            if a.is_empty() {
                return Ok(None);
            }
            session::client().fauto_ecarts(&a).await.map(Some)
        }
    });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let ecartes = RwSignal::new(Vec::<(Uuid, Uuid, Uuid)>::new());
    let confirmer = RwSignal::new(false);
    let a_preparer = RwSignal::new(Vec::<EcartChoisi>::new());
    let preparer = Callback::new(move |_| {
        let b = RegularisationsBody {
            annee_scolaire: demandee.get_untracked(),
            ecarts: a_preparer.get_untracked(),
        };
        ecriture.lancer(async move {
            let n = session::client().fauto_preparer_ecarts(&b).await?;
            Ok(format!(
                "{n} pièce(s) préparée(s) en brouillon, à relire puis émettre."
            ))
        });
    });
    view! {
        <p>"Après un changement de tarif, les élèves déjà facturés apparaissent ici. Rien n'est émis sans vous."</p>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="ecarts-annee" libelle="Année (ex. 2026-2027)" valeur=annee/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            ecartes.set(Vec::new());
            demandee.set(annee.get_untracked().trim().to_string());
            liste.refetch();
        })>"Chercher les écarts"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Comparaison en cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <Alerte niveau=Niveau::Succes titre="Aucun écart : le facturé correspond aux tarifs.".to_string()/> }.into_any(),
            Some(Ok(Some(l))) => {
                let possibles = StoredValue::new(l.iter().filter(|e| !e.a_la_main)
                    .map(|e| EcartChoisi { eleve_id: e.eleve_id, article_id: e.article_id, foyer_id: e.foyer_id })
                    .collect::<Vec<_>>());
                view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        a_preparer.set(possibles.get_value().into_iter()
                            .filter(|c| !ecartes.with(|x| x.contains(&(c.eleve_id, c.article_id, c.foyer_id))))
                            .take(500)
                            .collect());
                        confirmer.set(true);
                    })>"Préparer les pièces cochées"</Bouton>
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Écarts"</caption>
                        <thead><tr><th scope="col">"Préparer"</th><th scope="col">"Élève"</th><th scope="col">"Article"</th><th scope="col">"Foyer"</th>
                            <th scope="col">"Facturé"</th><th scope="col">"Attendu"</th><th scope="col">"Écart"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|e| {
                                let cle = (e.eleve_id, e.article_id, e.foyer_id);
                                let nature = if e.ecart_centimes > 0 { "Complément" } else { "Avoir" };
                                view! {
                                    <tr>
                                        <td>{if e.a_la_main {
                                            view! { <Badge libelle="À calculer à la main".to_string() ton=TonEtat::Avertissement/> }.into_any()
                                        } else {
                                            view! { <input type="checkbox" aria-label=format!("Préparer pour {}", e.eleve)
                                                prop:checked=move || !ecartes.with(|x| x.contains(&cle))
                                                on:change=move |_| ecartes.update(|x| match x.iter().position(|y| *y == cle) {
                                                    Some(i) => { x.remove(i); }
                                                    None => x.push(cle),
                                                })/> }.into_any()
                                        }}</td>
                                        <th scope="row">{e.eleve.clone()}
                                            {e.prepare.then(|| view! { " " <Badge libelle="Brouillon déjà préparé".to_string() ton=TonEtat::Ok/> })}
                                        </th>
                                        <td>{e.article.clone()}</td>
                                        <td>{e.foyer.clone()}</td>
                                        <td class="fin-nombre">{euros(e.facture_centimes)}</td>
                                        <td class="fin-nombre">{euros(e.attendu_centimes)}</td>
                                        <td class="fin-nombre">{format!("{nature} de {}", euros(e.ecart_centimes.abs()))}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }
        }}
        <Confirmation ouvert=confirmer id="suivi-ecarts" titre="Préparer ces pièces ?"
            message="Des compléments et des avoirs sont créés en brouillon. Ils ne partent qu'après émission."
            libelle_confirmer="Préparer" on_confirmer=preparer/>
    }
}
