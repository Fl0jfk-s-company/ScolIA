//! **Manuels** (socle 45, lot BIB8) : les titres au programme de chaque niveau, la distribution par classe et le retour.

use ent_types::cdi_manuels::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, Confirmation, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{nettoyer_code, resume_besoin, ETATS_RETOUR};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Manuels(cataloguer: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reference = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_manuels().await }
    });
    let classe = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Retour ecriture=ecriture/>
        {move || match reference.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des manuels…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reference.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <section aria-labelledby="cdi-distribution">
                    <h3 id="cdi-distribution" class="vs-section-titre">"Distribution par classe"</h3>
                    <Selection id="cdi-man-classe" libelle="Classe" valeur=classe
                        options={std::iter::once((String::new(), "Choisir une classe".to_string()))
                            .chain(r.classes.iter().map(|c| (c.id.to_string(), c.libelle.clone())))
                            .collect::<Vec<_>>()}/>
                    {move || classe.get().parse::<Uuid>().ok().map(|id| view! { <Classe id=id ecriture=ecriture version=version/> })}
                </section>
                <Programme r=r cataloguer=cataloguer ecriture=ecriture/>
            }.into_any(),
        }}
        <Suites ecriture=ecriture version=version/>
    }
}

#[component]
fn Retour(ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let etat = RwSignal::new("bon".to_string());
    let rendre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code_barres = match nettoyer_code(&code.get_untracked()) {
            Ok(c) => c,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let m = RendreManuel {
            code_barres,
            etat: etat.get_untracked(),
        };
        ecriture.lancer(async move {
            let degrade = session::client().cdi_rendre_manuel(&m).await?;
            code.try_set(String::new());
            Ok(if degrade {
                "Retour enregistré : dégradation à traiter.".to_string()
            } else {
                "Retour enregistré.".to_string()
            })
        });
    };
    view! {
        <section aria-labelledby="cdi-retour-manuel">
            <h3 id="cdi-retour-manuel" class="vs-section-titre">"Retour d'un manuel"</h3>
            <form class="dis-ligne" on:submit=rendre>
                <ChampTexte id="cdi-man-retour-code" libelle="Code-barres" valeur=code/>
                <Selection id="cdi-man-retour-etat" libelle="État constaté" valeur=etat
                    options={ETATS_RETOUR.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <button type="submit" class="ui-btn ui-btn--primaire">"Enregistrer le retour"</button>
            </form>
        </section>
    }
}

#[component]
fn Classe(id: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_manuels_classe(id).await }
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la classe…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) if d.eleves.is_empty() => view! { <EtatVide titre="Rien à distribuer" message="Aucun manuel au programme de cette classe."/> }.into_any(),
            Some(Ok(d)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {d.besoins.iter().map(|b| view! {
                        <li class="voy-ligne">
                            <span>{resume_besoin(b)}</span>
                            {(b.manque > 0).then(|| view! { <Badge libelle="À commander" ton=TonEtat::Mal/> })}
                        </li>
                    }).collect_view()}
                </ul>
                <ul class="voy-liste voy-liste--simple">
                    {d.eleves.into_iter().map(|e| view! { <Eleve e=e ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Eleve(e: EleveManuelsDto, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let eleve_id = e.eleve_id;
    let champ = format!("cdi-man-code-{eleve_id}");
    let libelle = format!("Scanner un manuel pour {}", e.eleve);
    let remettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code_barres = match nettoyer_code(&code.get_untracked()) {
            Ok(c) => c,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        let m = RemettreManuel {
            eleve_id,
            code_barres,
        };
        ecriture.lancer(async move {
            let titre = session::client().cdi_remettre_manuel(&m).await?;
            Ok(format!("Remis : {titre}."))
        });
    };
    let attendus = e.a_remettre.join(", ");
    view! {
        <li class="voy-ligne">
            <strong>{e.eleve}</strong>
            {(!attendus.is_empty()).then(|| view! {
                <span>{format!("À remettre : {attendus}")}</span>
                <form class="dis-ligne" on:submit=remettre>
                    <ChampTexte id=champ.clone() libelle=libelle.clone() valeur=code/>
                    <button type="submit" class="ui-btn ui-btn--secondaire">"Remettre"</button>
                </form>
            })}
            {e.remises.into_iter().map(|r| {
                let id = r.id;
                let confirmer = RwSignal::new(false);
                view! {
                    <p>
                        {format!("{} ({}) ", r.titre, r.code_barres)}
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Non rendu"</Bouton>
                        <Confirmation ouvert=confirmer id=format!("cdi-man-non-rendu-{id}") titre="Déclarer ce manuel non rendu ?"
                            message="L'exemplaire sera déclaré perdu et un dossier s'ouvrira au nom de l'élève." libelle_confirmer="Déclarer non rendu"
                            on_confirmer=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().cdi_manuel_non_rendu(id).await.map(|()| "Manuel déclaré non rendu.".to_string())
                                });
                            })/>
                    </p>
                }
            }).collect_view()}
        </li>
    }
}

#[component]
fn Programme(r: ReferenceManuelsDto, cataloguer: bool, ecriture: Ecriture) -> impl IntoView {
    let notice = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let offre = RwSignal::new(String::new());
    let mut niveaux: Vec<String> = r.classes.iter().map(|c| c.niveau.clone()).collect();
    niveaux.dedup();
    let ajouter = move |_| {
        let (Ok(notice_id), n) = (
            notice.get_untracked().parse::<Uuid>(),
            niveau.get_untracked(),
        ) else {
            return ecriture
                .erreur
                .set(Some("Choisissez le manuel et le niveau.".into()));
        };
        let t = NouveauTitreManuel {
            notice_id,
            niveau: n,
            offre_id: offre.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            session::client()
                .cdi_ajouter_titre_manuel(&t)
                .await
                .map(|()| "Manuel ajouté au programme.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-programme">
            <h3 id="cdi-programme" class="vs-section-titre">"Manuels au programme"</h3>
            {r.titres.is_empty().then(|| view! { <EtatVide titre="Aucun manuel" message="Cataloguez un document de nature « manuel », puis mettez-le au programme d'un niveau."/> })}
            <ul class="voy-liste voy-liste--simple">
                {r.titres.into_iter().map(|t| {
                    let id = t.id;
                    view! {
                        <li class="voy-ligne">
                            <span>{format!("{} · {}{} · {} exemplaire(s), {} disponible(s)", t.niveau, t.titre,
                                t.enseignement.map(|e| format!(" ({e})")).unwrap_or_default(), t.exemplaires, t.disponibles)}</span>
                            {cataloguer.then(|| view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cdi_retirer_titre_manuel(id).await.map(|()| "Manuel retiré du programme.".to_string())
                                    });
                                })>"Retirer"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {cataloguer.then(|| view! {
                <div class="dis-ligne">
                    <Selection id="cdi-man-notice" libelle="Manuel du catalogue" valeur=notice
                        options={std::iter::once((String::new(), "Choisir".to_string()))
                            .chain(r.notices.iter().map(|n| (n.id.to_string(), n.libelle.clone()))).collect::<Vec<_>>()}/>
                    <Selection id="cdi-man-niveau" libelle="Niveau" valeur=niveau
                        options={std::iter::once((String::new(), "Choisir".to_string()))
                            .chain(niveaux.iter().map(|n| (n.clone(), n.clone()))).collect::<Vec<_>>()}/>
                    <Selection id="cdi-man-offre" libelle="Élèves concernés" valeur=offre
                        options={std::iter::once((String::new(), "Tous les élèves du niveau".to_string()))
                            .chain(r.enseignements.iter().map(|n| (n.id.to_string(), n.libelle.clone()))).collect::<Vec<_>>()}/>
                </div>
                <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Mettre au programme"</Bouton>
            })}
        </section>
    }
}

#[component]
fn Suites(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().cdi_suites_manuels().await }
    });
    view! {
        {move || match liste.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <section aria-labelledby="cdi-suites">
                    <h3 id="cdi-suites" class="vs-section-titre">"Dégradations et manuels non rendus"</h3>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            let suite = if s.suite == "non_rendu" { "non rendu" } else { "dégradé" };
                            let confirmer = RwSignal::new(false);
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} · {} ({}) · {suite}", s.eleve, s.titre, s.code_barres)}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Classer"</Bouton>
                                    <Confirmation ouvert=confirmer id=format!("cdi-man-classer-{id}") titre="Classer ce dossier ?"
                                        message="Le nom de l'élève sera détaché de ce manuel, sans retour possible." libelle_confirmer="Classer"
                                        on_confirmer=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cdi_classer_manuel(id).await.map(|()| "Dossier classé.".to_string())
                                            });
                                        })/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}
