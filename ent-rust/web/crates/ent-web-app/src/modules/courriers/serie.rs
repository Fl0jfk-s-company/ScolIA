//! Le même courrier pour une classe ou une liste d'élèves : préparer, voir et corriger chaque cas, produire un PDF
//! par élève et un PDF groupé, puis déposer aux familles après confirmation.

use std::collections::BTreeMap;

use ent_web_api::{
    CasSerie, CibleCourrier, DemandeCourrier, DepotSerie, EcarteSerie, LigneSerie, LotSerie,
    ModeleCourrier, ProduitSerie, SelectionSerie,
};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{champs_communs, corrections, est_long};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

type Saisies = BTreeMap<String, RwSignal<String>>;

#[derive(Clone)]
struct Rang {
    ligne: LigneSerie,
    retenu: RwSignal<bool>,
    champs: Saisies,
}

fn lire(s: &Saisies) -> BTreeMap<String, String> {
    s.iter()
        .map(|(k, v)| (k.clone(), v.get_untracked()))
        .collect()
}

fn pdf(base64: &str) -> String {
    format!("data:application/pdf;base64,{base64}")
}

fn saisie(id: String, libelle: String, cle: &str, valeur: RwSignal<String>) -> AnyView {
    if est_long(cle) {
        view! { <ZoneTexte id=id libelle=libelle valeur=valeur/> }.into_any()
    } else {
        view! { <ChampTexte id=id libelle=libelle valeur=valeur/> }.into_any()
    }
}

fn liste_ecartes(l: Vec<EcarteSerie>) -> impl IntoView {
    (!l.is_empty()).then(|| {
        view! {
            <Alerte niveau=Niveau::Avertissement titre="À traiter à part">
                <ul>{l.into_iter().map(|e| view! { <li>{format!("{} : {}", e.nom, e.motif)}</li> }).collect_view()}</ul>
            </Alerte>
        }
    })
}

#[component]
pub fn Serie(
    modele: ModeleCourrier,
    /// Élève retenu dans la recherche au-dessus, à ajouter à la liste.
    eleve: RwSignal<String>,
    du: RwSignal<String>,
    au: RwSignal<String>,
) -> impl IntoView {
    let m = StoredValue::new(modele);
    let classe = RwSignal::new(String::new());
    let liste = RwSignal::new(Vec::<Uuid>::new());
    let rangs = RwSignal::new(Vec::<Rang>::new());
    let communs: StoredValue<Saisies> = StoredValue::new(m.with_value(|m| {
        m.champs
            .iter()
            .map(|c| (c.cle.clone(), RwSignal::new(String::new())))
            .collect()
    }));
    let proposes = RwSignal::new(Vec::<String>::new());
    let sensible = RwSignal::new(false);
    let deposable = RwSignal::new(false);
    let produit = RwSignal::new(None::<(LotSerie, ProduitSerie)>);
    let depot = RwSignal::new(None::<DepotSerie>);
    let apercu = RwSignal::new(None::<(String, String)>);
    let confirme = RwSignal::new(false);
    let sensible_confirme = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));

    let ajouter = Callback::new(move |_| {
        if let Ok(id) = Uuid::parse_str(&eleve.get_untracked()) {
            liste.update(|l| {
                if !l.contains(&id) {
                    l.push(id);
                }
            });
        }
    });

    let oublier = move || {
        produit.set(None);
        depot.set(None);
        apercu.set(None);
        confirme.set(false);
        sensible_confirme.set(false);
        erreur.set(None);
    };

    let preparer = Callback::new(move |_| {
        oublier();
        rangs.set(Vec::new());
        let s = SelectionSerie {
            classe: Some(classe.get_untracked().trim().to_string()).filter(|c| !c.is_empty()),
            eleve_ids: liste.get_untracked(),
            du: du.get_untracked().parse().ok(),
            au: au.get_untracked().parse().ok(),
        };
        if s.classe.is_none() && s.eleve_ids.is_empty() {
            erreur.set(Some("Indiquez une classe ou ajoutez des élèves.".into()));
            return;
        }
        ecriture.lancer(async move {
            let a = session::client()
                .preparer_serie(&m.with_value(|m| m.code.clone()), &s)
                .await?;
            sensible.set(a.sensible);
            deposable.set(a.deposable);
            let cles: Vec<String> =
                m.with_value(|m| m.champs.iter().map(|c| c.cle.clone()).collect());
            let n = a.eleves.len();
            let remplis: Vec<_> = a.eleves.iter().map(|e| &e.champs).collect();
            let libres = champs_communs(&cles, &remplis);
            // Une valeur tapée pour le lot précédent ne s'applique pas à un champ qui n'est plus affiché.
            communs.with_value(|s| {
                for (cle, signal) in s {
                    if !libres.contains(cle) {
                        signal.set(String::new());
                    }
                }
            });
            proposes.set(libres);
            rangs.set(
                a.eleves
                    .into_iter()
                    .map(|ligne| Rang {
                        retenu: RwSignal::new(true),
                        champs: cles
                            .iter()
                            .map(|k| {
                                let v = ligne.champs.get(k).cloned().unwrap_or_default();
                                (k.clone(), RwSignal::new(v))
                            })
                            .collect(),
                        ligne,
                    })
                    .collect(),
            );
            Ok(format!("{n} élève(s) : vérifiez avant de produire."))
        });
    });

    let lot = move || LotSerie {
        du: du.get_untracked().parse().ok(),
        au: au.get_untracked().parse().ok(),
        champs: communs
            .with_value(lire)
            .into_iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .collect(),
        eleves: rangs.with_untracked(|r| {
            r.iter()
                .filter(|r| r.retenu.get_untracked())
                .map(|r| CasSerie {
                    eleve_id: r.ligne.eleve_id,
                    champs: corrections(&r.ligne.champs, &lire(&r.champs)),
                })
                .collect()
        }),
        confirme: false,
        sensible_confirme: false,
    };

    let voir = Callback::new(move |id: Uuid| {
        apercu.set(None);
        let Some(r) = rangs.with_untracked(|r| r.iter().find(|r| r.ligne.eleve_id == id).cloned())
        else {
            return;
        };
        let mut champs = r.ligne.champs.clone();
        let l = lot();
        champs.extend(l.champs);
        champs.extend(corrections(&r.ligne.champs, &lire(&r.champs)));
        let d = DemandeCourrier {
            cible: CibleCourrier {
                eleve_id: Some(id),
                du: l.du,
                au: l.au,
                ..CibleCourrier::default()
            },
            champs,
            tables: BTreeMap::new(),
        };
        ecriture.lancer(async move {
            let a = session::client()
                .produire_courrier(&m.with_value(|m| m.code.clone()), &d)
                .await?;
            apercu.set(Some((pdf(&a.pdf_base64), a.nom)));
            Ok("Aperçu prêt.".to_string())
        });
    });

    let produire = Callback::new(move |_| {
        oublier();
        let l = lot();
        if l.eleves.is_empty() {
            erreur.set(Some("Aucun élève retenu.".into()));
            return;
        }
        ecriture.lancer(async move {
            let p = session::client()
                .produire_serie(&m.with_value(|m| m.code.clone()), &l)
                .await?;
            let n = p.documents.len();
            produit.set(Some((l, p)));
            Ok(format!("{n} document(s) prêt(s)."))
        });
    });

    let deposer = Callback::new(move |_| {
        depot.set(None);
        erreur.set(None);
        let Some((mut l, p)) = produit.get_untracked() else {
            return;
        };
        if lot() != l {
            oublier();
            erreur.set(Some(
                "La saisie a changé : produisez à nouveau les PDF avant de déposer.".into(),
            ));
            return;
        }
        if !confirme.get_untracked()
            || (sensible.get_untracked() && !sensible_confirme.get_untracked())
        {
            erreur.set(Some("Cochez la confirmation avant de déposer.".into()));
            return;
        }
        // On ne dépose que les documents qui ont été produits, donc relisibles.
        l.eleves
            .retain(|c| p.documents.iter().any(|d| d.eleve_id == c.eleve_id));
        l.confirme = true;
        l.sensible_confirme = sensible_confirme.get_untracked();
        ecriture.lancer(async move {
            let d = session::client()
                .deposer_serie(&m.with_value(|m| m.code.clone()), &l)
                .await?;
            let n = d.deposes;
            depot.set(Some(d));
            confirme.set(false);
            sensible_confirme.set(false);
            Ok(format!("{n} dépôt(s) dans l'espace des familles."))
        });
    });

    view! {
        <details>
            <summary>"Pour une classe ou plusieurs élèves"</summary>
            <ChampTexte id="co-s-classe" libelle="Classe" valeur=classe/>
            <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter l'élève retenu à la liste"</Bouton>
            {move || {
                let n = liste.get().len();
                (n > 0).then(|| view! {
                    <p>{format!("{n} élève(s) dans la liste.")}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| liste.set(Vec::new()))>"Vider la liste"</Bouton>
                })
            }}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=preparer>"Préparer le lot"</Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || (!rangs.with(Vec::is_empty)).then(|| view! {
                <h3>"Valeurs communes à tout le lot"</h3>
                <p>"Laissez vide ce que l'ENT remplit élève par élève."</p>
                {m.with_value(|m| m.champs.iter().filter(|c| proposes.with(|p| p.contains(&c.cle))).map(|c| {
                    saisie(format!("co-s-{}", c.cle), c.libelle.clone(), &c.cle, communs.with_value(|s| s[&c.cle]))
                }).collect_view())}
                <h3>"Élèves"</h3>
                <ul>
                    {rangs.get().into_iter().map(|r| {
                        let id = r.ligne.eleve_id;
                        let nom = format!("{} {} {}", r.ligne.nom, r.ligne.prenom, r.ligne.classe.clone().unwrap_or_default());
                        let manque = (!r.ligne.manquants.is_empty())
                            .then(|| format!("À compléter : {}.", r.ligne.manquants.join(", ")));
                        let champs = r.champs.clone();
                        view! {
                            <li>
                                <Case id=format!("co-s-r-{id}") libelle=nom coche=r.retenu/>
                                {manque.map(|t| view! { <span>{t}</span> })}
                                <details>
                                    <summary>"Voir ou corriger ce cas"</summary>
                                    {m.with_value(|m| m.champs.iter().map(|c| {
                                        saisie(format!("co-s-{id}-{}", c.cle), c.libelle.clone(), &c.cle, champs[&c.cle])
                                    }).collect_view())}
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| voir.run(id))>"Aperçu"</Bouton>
                                </details>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {move || apercu.get().map(|(href, nom)| view! { <a href=href download=nom.clone()>{format!("Ouvrir l'aperçu {nom}")}</a> })}
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=produire>"Produire les PDF"</Bouton>
            })}
            {move || erreur.get().map(|e| view! { <p class="champ-erreur" role="alert">{e}</p> })}
            {move || produit.get().map(|(_, p)| view! {
                {p.groupe_base64.as_ref().map(|g| view! {
                    <p><a href=pdf(g) download="lot.pdf">"Enregistrer le PDF groupé à imprimer"</a></p>
                })}
                <ul>
                    {p.documents.iter().map(|d| view! {
                        <li><a href=pdf(&d.pdf_base64) download=d.nom.clone()>{format!("Enregistrer {}", d.nom)}</a></li>
                    }).collect_view()}
                </ul>
                {liste_ecartes(p.ecartes.clone())}
                {(!p.documents.is_empty() && !deposable.get()).then(|| view! {
                    <p>"Ce document n'est pas destiné à la famille : gardez le PDF."</p>
                })}
                {(!p.documents.is_empty() && deposable.get()).then(|| view! {
                    <h3>"Déposer aux familles"</h3>
                    <Case id="co-s-confirme" libelle="J'ai relu les documents : les déposer dans l'espace des familles concernées." coche=confirme/>
                    {move || sensible.get().then(|| view! {
                        <Case id="co-s-sensible" libelle="Ce document est sensible : je confirme qu'il peut être déposé en ligne." coche=sensible_confirme/>
                    })}
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=deposer>"Déposer aux familles"</Bouton>
                })}
            })}
            {move || depot.get().map(|d| view! {
                <p role="status">{format!("{} déposé(s), {} déjà dans l'espace.", d.deposes, d.deja)}</p>
                {liste_ecartes(d.ecartes)}
            })}
        </details>
    }
}
