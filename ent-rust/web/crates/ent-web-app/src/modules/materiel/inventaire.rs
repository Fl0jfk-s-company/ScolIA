//! Matériel (socle 44, lot M4) : import du tableur, inventaire par pointage, étiquettes à imprimer. L'écran n'ajoute aucune
//! règle : l'analyse du tableur, l'unicité de l'inventaire ouvert et les écarts sont ceux du serveur. Rien n'est marqué perdu
//! en silence : la déclaration de perte reste le geste « Perdu » de l'inventaire.

use ent_types::materiel::{ImportRapportDto, InventaireDto};
use ent_web_ui::{Bouton, ChampTexte, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    alertes_tableau, libelle_etat_bien, ligne_erreur_import, ligne_parc, ligne_pret, resume_import,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn ImportTableur(ecriture: Ecriture) -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let rapport = RwSignal::new(None::<ImportRapportDto>);
    let lancer = move |appliquer: bool| {
        let c = contenu.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().materiel_import(&c, appliquer).await?;
            let msg = resume_import(&r);
            rapport.set(Some(r));
            Ok(msg)
        });
    };
    view! {
        <section aria-labelledby="mat-import">
            <h2 id="mat-import" class="vs-section-titre">"Importer un tableur"</h2>
            <p class="texte-attenue">"Exportez votre tableur en CSV (colonnes : étiquette, catégorie, libellé, numéro de série, lieu) et collez-le ici. L'import est tout ou rien : une ligne en erreur et rien n'est créé. Les étiquettes déjà présentes sont ignorées."</p>
            <ZoneTexte id="mat-import-contenu" libelle="Contenu du tableur (CSV)" valeur=contenu/>
            <div class="voy-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>"Simuler"</Bouton>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>"Importer"</Bouton>
            </div>
            {move || rapport.get().map(|r| {
                let erreurs: Vec<String> = r.erreurs.iter().map(ligne_erreur_import).collect();
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {erreurs.into_iter().map(|e| view! { <li class="voy-ligne champ-erreur">{e}</li> }).collect_view()}
                    </ul>
                }
            })}
        </section>
    }
}

#[component]
pub fn InventairePointage(ecriture: Ecriture) -> impl IntoView {
    let inventaires =
        LocalResource::new(|| async { session::client().materiel_inventaires().await });
    let libelle = RwSignal::new(String::new());
    let etiquette = RwSignal::new(String::new());
    let message = RwSignal::new(None::<String>);
    let ecarts = RwSignal::new(None::<Uuid>);
    view! {
        <section aria-labelledby="mat-inv-pointage">
            <h2 id="mat-inv-pointage" class="vs-section-titre">"Inventaire par pointage"</h2>
            {move || match inventaires.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des inventaires…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| inventaires.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let ouvert: Option<InventaireDto> = l.iter().find(|i| i.statut == "ouvert").cloned();
                    match ouvert {
                        None => view! {
                            <ChampTexte id="mat-inv-libelle" libelle="Nom de l'inventaire (ex. fin d'année 2026)" valeur=libelle/>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let t = libelle.get_untracked();
                                if t.trim().is_empty() {
                                    message.set(Some("Donnez un nom à l'inventaire.".into()));
                                    return;
                                }
                                message.set(None);
                                ecriture.lancer(async move {
                                    session::client().materiel_inventaire_ouvrir(t.trim()).await?;
                                    inventaires.refetch();
                                    Ok("Inventaire ouvert.".to_string())
                                })
                            })>"Ouvrir un inventaire"</Bouton>
                        }.into_any(),
                        Some(inv) => {
                            let id = inv.id;
                            view! {
                                <p role="status">{format!("« {} » : {} bien(s) pointé(s) sur {}.", inv.libelle, inv.pointes, inv.attendus)}</p>
                                <ChampTexte id="mat-inv-etiquette" libelle="Étiquette lue ou saisie" valeur=etiquette/>
                                <div class="voy-actions">
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let e = etiquette.get_untracked();
                                        if e.trim().is_empty() {
                                            message.set(Some("Saisissez ou scannez une étiquette.".into()));
                                            return;
                                        }
                                        message.set(None);
                                        ecriture.lancer(async move {
                                            let p = session::client().materiel_pointer(id, e.trim()).await?;
                                            etiquette.set(String::new());
                                            inventaires.refetch();
                                            Ok(if p.a_examiner {
                                                format!("{} pointé, mais déclaré perdu ou réformé : à examiner.", p.etiquette)
                                            } else if p.deja {
                                                format!("{} était déjà pointé.", p.etiquette)
                                            } else {
                                                format!("{} pointé.", p.etiquette)
                                            })
                                        })
                                    })>"Pointer"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecarts.set(Some(id)))>"Voir les non retrouvés"</Bouton>
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().materiel_inventaire_clore(id).await?;
                                            ecarts.set(None);
                                            inventaires.refetch();
                                            Ok("Inventaire clos. Aucun bien n'a été modifié.".to_string())
                                        })
                                    })>"Clore l'inventaire"</Bouton>
                                </div>
                            }.into_any()
                        }
                    }
                }
            }}
            {move || message.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Ecarts ecarts=ecarts ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Ecarts(ecarts: RwSignal<Option<Uuid>>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let id = ecarts.get();
        async move {
            match id {
                None => Ok(Vec::new()),
                Some(i) => session::client().materiel_ecarts(i).await,
            }
        }
    });
    view! {
        {move || ecarts.get().map(|_| match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des écarts…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Tout a été retrouvé."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <h3 class="vs-section-titre">"Non retrouvés"</h3>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|b| {
                        let (id, version) = (b.id, b.version);
                        let texte = format!("{} · {} · {}", b.etiquette, b.libelle, libelle_etat_bien(&b.etat));
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().materiel_bien_etat(id, "perdu", version).await?;
                                        liste.refetch();
                                        Ok("Bien déclaré perdu.".to_string())
                                    })
                                })>"Déclarer perdu"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        })}
    }
}

#[component]
pub fn Etiquettes() -> impl IntoView {
    let etiquettes = LocalResource::new(|| async { session::client().materiel_etiquettes().await });
    view! {
        <section aria-labelledby="mat-etiquettes" class="mat-etiquettes">
            <h2 id="mat-etiquettes" class="vs-section-titre">"Étiquettes à imprimer"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                if let Some(w) = web_sys::window() {
                    let _ = w.print();
                }
            })>"Imprimer la page"</Bouton>
            {move || match etiquettes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des étiquettes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etiquettes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun bien à étiqueter."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| view! {
                            <li class="voy-ligne">
                                <strong>{e.etiquette.clone()}</strong>
                                <span>{format!(" · {}{}", e.libelle, e.lieu_libelle.map(|l| format!(" · {l}")).unwrap_or_default())}</span>
                                <code>{e.code}</code>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
pub fn Tableau(ecriture: Ecriture) -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().materiel_tableau().await });
    let restitutions =
        LocalResource::new(|| async { session::client().materiel_restitutions().await });
    view! {
        <section aria-labelledby="mat-tableau">
            <h2 id="mat-tableau" class="vs-section-titre">"Tableau de bord"</h2>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du tableau de bord…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) => {
                    let alertes = alertes_tableau(&t);
                    let lignes: Vec<String> = t.parc.iter().map(ligne_parc).collect();
                    let resume = format!(
                        "{} demande(s) d'intervention ouverte(s) · {} réservation(s) à venir · « ancien » = acquis depuis {} ans ou plus.",
                        t.interventions_ouvertes, t.reservations_a_venir, t.age_ancien_annees
                    );
                    view! {
                        {(!alertes.is_empty()).then(|| view! {
                            <ul class="voy-liste voy-liste--simple" role="status">
                                {alertes.into_iter().map(|a| view! { <li class="voy-ligne"><strong>{a}</strong></li> }).collect_view()}
                            </ul>
                        })}
                        <ul class="voy-liste voy-liste--simple">
                            {lignes.into_iter().map(|l| view! { <li class="voy-ligne">{l}</li> }).collect_view()}
                        </ul>
                        <p class="texte-attenue">{resume}</p>
                    }.into_any()
                }
            }}
            {move || match restitutions.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3 class="vs-section-titre">"À récupérer après un départ d'élève"</h3>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| {
                            let (id, texte) = (p.id, ligne_pret(&p));
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().materiel_retour(id, None).await?;
                                            restitutions.refetch();
                                            tableau.refetch();
                                            Ok("Retour enregistré.".to_string())
                                        })
                                    })>"Marquer comme rendu"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
