//! Courriers, convocations et listes : `/web/documents/courriers`. Choisir un document, désigner l'élève, la classe ou
//! l'agent, vérifier ce que l'ENT a rempli, corriger au besoin, enregistrer le PDF. Le serveur ne propose que les
//! documents que la personne a le droit de produire et revérifie chaque demande.

pub mod modele;
mod serie;

use std::collections::BTreeMap;

use ent_web_api::{CibleCourrier, DemandeCourrier, ModeleCourrier};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{cible_de, est_long, grouper, manquants, tableau_en_texte, texte_en_tableau, Cible};

#[component]
pub fn PageCourriers() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Courriers et listes"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Courriers et listes".to_string()
            sous_titre="Convocations, courriers, attestations et listes, remplis depuis l'ENT.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Catalogue/> }.into_any(),
        }}
    }
}

#[component]
fn Catalogue() -> impl IntoView {
    let modeles = LocalResource::new(|| async { session::client().modeles_courriers().await });
    let recherche = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<ModeleCourrier>);
    view! {
        {move || match modeles.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des documents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun document" message="Vos droits ne permettent de produire aucun de ces documents."/> }.into_any(),
            Some(Ok(l)) => {
                let l = StoredValue::new(l);
                view! {
                    <ChampTexte id="co-recherche" libelle="Chercher un document" valeur=recherche genre="search"/>
                    {move || l.with_value(|l| grouper(l, &recherche.get()).into_iter().map(|(domaine, docs)| view! {
                        <section aria-label=domaine>
                            <h2 class="vs-section-titre">{domaine}</h2>
                            <div class="ui-barre-action">
                                {docs.into_iter().map(|m| {
                                    let m = m.clone();
                                    let titre = m.titre.clone();
                                    view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(m.clone())))>{titre}</Bouton>
                                    }
                                }).collect_view()}
                            </div>
                        </section>
                    }).collect_view())}
                }.into_any()
            }
        }}
        {move || choisi.get().map(|m| view! { <Preparation modele=m/> })}
    }
}

#[component]
fn Preparation(modele: ModeleCourrier) -> impl IntoView {
    let cible = cible_de(&modele.domaine, &modele.code);
    let titre = modele.titre.clone();
    let a_relire = modele.a_relire.clone();
    let code = StoredValue::new(modele.code.clone());
    let m = StoredValue::new(modele);
    let champs: StoredValue<BTreeMap<String, RwSignal<String>>> =
        StoredValue::new(m.with_value(|m| {
            m.champs
                .iter()
                .map(|c| (c.cle.clone(), RwSignal::new(String::new())))
                .collect()
        }));
    let tableaux: StoredValue<BTreeMap<String, RwSignal<String>>> =
        StoredValue::new(m.with_value(|m| {
            m.tables
                .iter()
                .map(|t| (t.cle.clone(), RwSignal::new(String::new())))
                .collect()
        }));
    let recherche = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let agent = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let (du, au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let destinataire = RwSignal::new(String::new());
    let destinataires = RwSignal::new(Vec::<(String, String)>::new());
    let lien = RwSignal::new(None::<(String, String)>);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));

    let eleves = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            if q.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().messagerie_chercher_eleves(&q).await
            }
        }
    });

    let cible_saisie = move || CibleCourrier {
        eleve_id: Uuid::parse_str(&eleve.get_untracked()).ok(),
        destinataire_id: Uuid::parse_str(&destinataire.get_untracked()).ok(),
        agent_id: Uuid::parse_str(&agent.get_untracked()).ok(),
        classe: Some(classe.get_untracked().trim().to_string()).filter(|c| !c.is_empty()),
        du: du.get_untracked().parse().ok(),
        au: au.get_untracked().parse().ok(),
    };

    let remplir = Callback::new(move |_| {
        lien.set(None);
        let c = cible_saisie();
        ecriture.lancer(async move {
            let p = session::client().preparer_courrier(&code.get_value(), &c).await?;
            champs.with_value(|s| {
                for (cle, signal) in s {
                    if let Some(v) = p.champs.get(cle) {
                        signal.set(v.clone());
                    }
                }
            });
            tableaux.with_value(|s| {
                for (cle, signal) in s {
                    if let Some(v) = p.tables.get(cle) {
                        signal.set(tableau_en_texte(v));
                    }
                }
            });
            destinataires.set(p.destinataires.iter().map(|d| (d.personne_id.to_string(), d.nom.clone())).collect());
            let protege = p.destinataires.iter().any(|d| d.adresse_protegee);
            Ok(if protege {
                "Rempli. Une adresse protégée n'est pas écrite : remettez ce courrier en main propre.".to_string()
            } else {
                "Rempli depuis l'ENT : vérifiez avant d'imprimer.".to_string()
            })
        });
    });

    let produire = Callback::new(move |_| {
        lien.set(None);
        let saisie: BTreeMap<String, String> = champs.with_value(|s| {
            s.iter()
                .map(|(k, v)| (k.clone(), v.get_untracked()))
                .collect()
        });
        let vides = m.with_value(|m| manquants(&m.champs, &saisie));
        if !vides.is_empty() {
            erreur.set(Some(format!("À remplir : {}.", vides.join(", "))));
            return;
        }
        erreur.set(None);
        let tables = m.with_value(|m| {
            m.tables
                .iter()
                .filter_map(|t| {
                    tableaux
                        .with_value(|s| s.get(&t.cle).map(|v| v.get_untracked()))
                        .map(|v| (t.cle.clone(), texte_en_tableau(&v, t.colonnes.len())))
                })
                .collect()
        });
        let d = DemandeCourrier {
            cible: cible_saisie(),
            champs: saisie,
            tables,
        };
        ecriture.lancer(async move {
            let a = session::client()
                .produire_courrier(&code.get_value(), &d)
                .await?;
            lien.set(Some((
                format!("data:application/pdf;base64,{}", a.pdf_base64),
                a.nom,
            )));
            Ok("Document prêt.".to_string())
        });
    });

    view! {
        <section aria-labelledby="co-doc" class="ra-formulaire">
            <h2 id="co-doc" class="vs-section-titre">{titre}</h2>
            {a_relire.map(|t| view! { <Alerte niveau=Niveau::Avertissement titre="À faire relire par un juriste avant le premier usage">{t}</Alerte> })}
            <RetourEcriture ecriture=ecriture/>
            {(cible == Cible::Eleve).then(|| view! {
                <ChampTexte id="co-eleve-q" libelle="Élève (deux lettres au moins)" valeur=recherche genre="search"/>
                {move || match eleves.get() {
                    Some(Ok(l)) if !l.is_empty() => {
                        let options = std::iter::once((String::new(), "Choisir".to_string()))
                            .chain(l.iter().map(|e| (
                                e.id.to_string(),
                                format!("{} {} {}", e.nom, e.prenom, e.classe.clone().unwrap_or_default()),
                            )))
                            .collect::<Vec<_>>();
                        view! { <Selection id="co-eleve" libelle="Élève retenu" valeur=eleve options=options/> }.into_any()
                    }
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                    _ => ().into_any(),
                }}
                <ChampTexte id="co-du" libelle="Période : du" valeur=du genre="date"/>
                <ChampTexte id="co-au" libelle="au" valeur=au genre="date"/>
                {move || {
                    let l = destinataires.get();
                    (l.len() > 1).then(|| view! { <Selection id="co-dest" libelle="Adressé à" valeur=destinataire options=l/> })
                }}
            })}
            {(cible == Cible::Classe).then(|| view! { <ChampTexte id="co-classe" libelle="Classe" valeur=classe/> })}
            {(cible == Cible::Agent).then(|| view! {
                <ChampTexte id="co-agent" libelle="Identifiant de la fiche du personnel" valeur=agent
                    aide="Visible à la fin de l'adresse de la fiche, dans l'annuaire du personnel."/>
            })}
            {(cible != Cible::Aucune).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=remplir>"Remplir depuis l'ENT"</Bouton>
            })}
            {m.with_value(|m| m.champs.iter().map(|c| {
                let signal = champs.with_value(|s| s[&c.cle]);
                let id = format!("co-c-{}", c.cle);
                let libelle = if c.requis { c.libelle.clone() } else { format!("{} (facultatif)", c.libelle) };
                if est_long(&c.cle) {
                    view! { <ZoneTexte id=id libelle=libelle valeur=signal/> }.into_any()
                } else {
                    view! { <ChampTexte id=id libelle=libelle valeur=signal/> }.into_any()
                }
            }).collect_view())}
            {m.with_value(|m| m.tables.iter().map(|t| {
                let signal = tableaux.with_value(|s| s[&t.cle]);
                let colonnes = t.colonnes.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" ; ");
                view! {
                    <ZoneTexte id=format!("co-t-{}", t.cle) libelle=format!("Lignes du tableau : {colonnes}") valeur=signal
                        aide="Une ligne par rang, colonnes séparées par un point-virgule."/>
                }
            }).collect_view())}
            {move || erreur.get().map(|e| view! { <p class="champ-erreur" role="alert">{e}</p> })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=produire>"Préparer le PDF"</Bouton>
            {move || lien.get().map(|(href, nom)| view! { <a href=href download=nom.clone()>{format!("Enregistrer {nom}")}</a> })}
        </section>
        {m.with_value(|m| modele::se_fait_en_serie(&m.domaine, &m.code).then(|| view! {
            <serie::Serie modele=m.clone() eleve=eleve du=du au=au/>
        }))}
        <Reglage code=code.get_value()/>
    }
}

/// Texte propre à l'établissement. Le serveur refuse l'écriture sans le droit de paramétrer les modèles.
#[component]
fn Reglage(code: String) -> impl IntoView {
    let code = StoredValue::new(code);
    let lu = LocalResource::new(move || async move {
        session::client().reglage_courrier(&code.get_value()).await
    });
    let corps = RwSignal::new(String::new());
    let ajout = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    Effect::new(move |_| {
        if let Some(Ok(r)) = lu.get() {
            corps.set(r.corps.clone().unwrap_or_else(|| r.texte_fourni.clone()));
            ajout.set(r.ajout.clone().unwrap_or_default());
        }
    });
    let enregistrer = Callback::new(move |_| {
        let fourni = lu
            .get_untracked()
            .and_then(Result::ok)
            .map(|r| r.texte_fourni.clone())
            .unwrap_or_default();
        let c = corps.get_untracked();
        let c =
            (!c.trim().is_empty() && c.replace("\r\n", "\n").trim() != fourni.trim()).then_some(c);
        let a = Some(ajout.get_untracked()).filter(|a| !a.trim().is_empty());
        ecriture.lancer(async move {
            session::client()
                .regler_courrier(&code.get_value(), c.as_deref(), a.as_deref())
                .await?;
            Ok("Texte enregistré pour les prochains documents.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Adapter le texte à l'établissement"</summary>
            <RetourEcriture ecriture=ecriture/>
            <ZoneTexte id="co-ajout" libelle="Paragraphe à ajouter (facultatif)" valeur=ajout/>
            <ZoneTexte id="co-corps" libelle="Texte du document" valeur=corps
                aide="Les mots entre accolades sont remplis par l'ENT. Les mentions obligatoires ne peuvent pas être retirées."/>
            <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer le texte"</Bouton>
        </details>
    }
}
