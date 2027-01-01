//! **Suivi des manuels** (socle 45, lot BIB8) : campagnes datées, échanges, accusés de réception, et ce que voient l'élève et
//! sa famille.

use ent_types::cdi_manuels::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    Bouton, Case, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date_fr, date_saisie, lire_heure};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SuiviManuels(
    classes: Vec<ClasseManuelsDto>,
    cataloguer: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ici = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ici.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Echanges version=version ici=ici/>
        <Campagnes classes=classes ecriture=ecriture version=version ici=ici/>
        <Accuses cataloguer=cataloguer ecriture=ecriture ici=ici/>
    }
}

#[component]
fn Echanges(version: RwSignal<u32>, ici: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = (version.get(), ici.get());
        async move { session::client().cdi_echanges_manuels().await }
    });
    view! {
        {move || match liste.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <section aria-labelledby="cdi-echanges">
                    <h3 id="cdi-echanges" class="vs-section-titre">"Manuels à échanger"</h3>
                    <p class="texte-attenue">"Changement de classe, de groupe ou d'option : enregistrez le retour, puis la remise."</p>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|e| {
                            let rendre = e.a_rendre.iter().map(|m| format!("{} ({})", m.titre, m.code_barres)).collect::<Vec<_>>().join(", ");
                            view! {
                                <li class="voy-ligne">
                                    <strong>{e.eleve}</strong>
                                    <span>{format!("Rend : {rendre}. Reçoit : {}.", e.a_remettre.join(", "))}</span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Campagnes(
    classes: Vec<ClasseManuelsDto>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
    ici: RwSignal<u32>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = (version.get(), ici.get());
        async move { session::client().cdi_campagnes_manuels().await }
    });
    let sorte = RwSignal::new("distribution".to_string());
    let libelle = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    // Passages préparés avant l'ouverture : (classe affichée, passage).
    let passages = RwSignal::new(Vec::<(String, NouveauPassageManuels)>::new());
    let noms: Vec<(String, String)> = classes
        .iter()
        .map(|c| (c.id.to_string(), c.libelle.clone()))
        .collect();
    let options = std::iter::once((String::new(), "Choisir une classe".to_string()))
        .chain(noms.iter().cloned())
        .collect::<Vec<_>>();
    let ajouter = move |_| {
        let (Ok(classe_id), Some(j)) = (
            classe.get_untracked().parse::<Uuid>(),
            date_saisie(&jour.get_untracked()),
        ) else {
            return ecriture
                .erreur
                .set(Some("Choisissez la classe et le jour du passage.".into()));
        };
        let nom = noms
            .iter()
            .find(|n| n.0 == classe_id.to_string())
            .map(|n| n.1.clone())
            .unwrap_or_default();
        let p = NouveauPassageManuels {
            classe_id,
            jour: j,
            heure: lire_heure(&heure.get_untracked()),
            lieu: lieu.get_untracked(),
        };
        passages.update(|l| {
            l.retain(|x| x.1.classe_id != classe_id);
            l.push((nom, p));
        });
        ecriture.erreur.set(None);
    };
    let ouvrir = move |_| {
        let n = NouvelleCampagneManuels {
            sorte: sorte.get_untracked(),
            libelle: libelle.get_untracked(),
            passages: passages.get_untracked().into_iter().map(|p| p.1).collect(),
        };
        ecriture.lancer(async move {
            session::client().cdi_ouvrir_campagne_manuels(&n).await?;
            passages.try_set(Vec::new());
            Ok("Campagne ouverte. Aucun message n'a été envoyé.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-campagnes">
            <h3 id="cdi-campagnes" class="vs-section-titre">"Campagnes de distribution et de retour"</h3>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des campagnes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune campagne" message="Préparez les passages ci-dessous."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| view! { <Campagne c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="dis-ligne">
                <Selection id="cdi-camp-sorte" libelle="Campagne" valeur=sorte
                    options=vec![("distribution".to_string(), "Distribution".to_string()), ("retour".to_string(), "Retour".to_string())]/>
                <ChampTexte id="cdi-camp-nom" libelle="Nom de la campagne" valeur=libelle/>
            </div>
            <div class="dis-ligne">
                <Selection id="cdi-camp-classe" libelle="Classe" valeur=classe options=options/>
                <ChampTexte id="cdi-camp-jour" libelle="Jour" genre="date" valeur=jour/>
                <ChampTexte id="cdi-camp-heure" libelle="Heure" genre="time" valeur=heure/>
                <ChampTexte id="cdi-camp-lieu" libelle="Salle" valeur=lieu/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter ce passage"</Bouton>
            </div>
            <ul class="voy-liste voy-liste--simple">
                {move || passages.get().into_iter().map(|(nom, p)| view! {
                    <li class="voy-ligne">{format!("{nom} · {} {}", date_fr(p.jour), p.lieu)}</li>
                }).collect_view()}
            </ul>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(ouvrir)>"Ouvrir la campagne"</Bouton>
        </section>
    }
}

#[component]
fn Campagne(c: CampagneManuelsDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let retour = c.sorte == "retour";
    let titre = format!(
        "{} ({}{})",
        c.libelle,
        if retour { "retour" } else { "distribution" },
        if c.close { ", close" } else { "" }
    );
    view! {
        <li class="voy-ligne">
            <strong>{titre}</strong>
            {c.passages.into_iter().map(|p| {
                let heure = p.heure.map(|h| format!(" à {}", h.format("%H:%M"))).unwrap_or_default();
                let reste = if retour { "à rendre" } else { "à remettre" };
                view! {
                    <p>{format!("{} · {}{heure} {} · {} manuel(s) {reste}", p.classe, date_fr(p.jour), p.lieu, p.restants)}</p>
                }
            }).collect_view()}
            {(!c.close).then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().cdi_clore_campagne_manuels(id).await.map(|()| "Campagne close.".to_string())
                    });
                })>"Clore"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Accuses(cataloguer: bool, ecriture: Ecriture, ici: RwSignal<u32>) -> impl IntoView {
    let reglage = LocalResource::new(move || {
        let _ = ici.get();
        async move { session::client().cdi_reglage_manuels().await }
    });
    let liste = LocalResource::new(move || {
        let _ = ici.get();
        async move { session::client().cdi_accuses_manuels().await }
    });
    view! {
        {move || match reglage.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => view! {
                <section aria-labelledby="cdi-accuses">
                    <h3 id="cdi-accuses" class="vs-section-titre">"Accusés de réception"</h3>
                    {cataloguer.then(|| view! { <Activation actif=r.accuse_actif ecriture=ecriture/> })}
                    {r.accuse_actif.then(|| view! {
                        <p class="texte-attenue">"La demande se fait classe par classe, sous la distribution."</p>
                        {move || match liste.get() {
                            Some(Ok(l)) => view! {
                                <ul class="voy-liste voy-liste--simple">
                                    {l.into_iter().map(|a| view! {
                                        <li class="voy-ligne">{match a.accuse_le {
                                            Some(d) => format!("{} · confirmé le {}", a.eleve, date_fr(d)),
                                            None => format!("{} · demandé le {}, sans réponse", a.eleve, date_fr(a.demande_le)),
                                        }}</li>
                                    }).collect_view()}
                                </ul>
                            }.into_any(),
                            _ => ().into_any(),
                        }}
                    })}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Activation(actif: bool, ecriture: Ecriture) -> impl IntoView {
    let coche = RwSignal::new(actif);
    view! {
        <Case id="cdi-accuse-actif" libelle="Demander aux familles et aux élèves d'accuser réception" coche=coche/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let r = ReglageManuels { accuse_actif: coche.get_untracked() };
            ecriture.lancer(async move {
                session::client().cdi_regler_manuels(&r).await.map(|()| "Réglage enregistré.".to_string())
            });
        })>"Enregistrer le réglage"</Bouton>
    }
}

/// Gestes d'une classe : préparer ou défaire les kits, demander l'accusé de réception (envoi confirmé).
#[component]
pub fn GestesClasse(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let confirmer = RwSignal::new(false);
    view! {
        <div class="dis-ligne">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let r = session::client().cdi_preparer_kits(id).await?;
                    Ok(format!("{} manuel(s) préparé(s), {} sans exemplaire disponible.", r.prepares, r.manquants))
                });
            })>"Préparer les kits"</Bouton>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cdi_annuler_kits(id).await.map(|()| "Kits défaits.".to_string())
                });
            })>"Défaire les kits"</Bouton>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| confirmer.set(true))>"Demander l'accusé de réception"</Bouton>
        </div>
        <Confirmation ouvert=confirmer id=format!("cdi-accuse-{id}") titre="Envoyer la demande ?"
            message="Les élèves de la classe qui ont des manuels, et les responsables des mineurs, recevront une demande d'accusé de réception."
            libelle_confirmer="Envoyer"
            on_confirmer=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let n = session::client().cdi_demander_accuses(id).await?;
                    Ok(format!("Demande envoyée pour {n} élève(s)."))
                });
            })/>
    }
}

/// Liste des manuels d'un élève et accusé de réception, pour lui-même ou sa famille.
#[component]
pub fn ManuelsEleve(
    /// Absent : les miens.
    #[prop(optional)]
    enfant: Option<Uuid>,
) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        match enfant {
            Some(id) => session::client().cdi_manuels_enfant(id).await,
            None => session::client().cdi_mes_manuels().await,
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            Some(Ok(m)) if !m.manuels.is_empty() || m.accuse.is_some() => view! {
                <div>
                    <p>"Manuels scolaires"</p>
                    <ul class="voy-liste voy-liste--simple">
                        {m.manuels.into_iter().map(|x| view! { <li class="voy-ligne">{format!("{} (code {})", x.titre, x.code_barres)}</li> }).collect_view()}
                    </ul>
                    {m.accuse.map(|a| {
                        let id = a.id;
                        match a.accuse_le {
                            Some(d) => view! { <p class="texte-attenue">{format!("Réception confirmée le {}.", date_fr(d))}</p> }.into_any(),
                            None => view! {
                                <p>{format!("À confirmer : {}", a.liste.join(", "))}</p>
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cdi_accuser_manuels(id).await.map(|()| "Réception confirmée.".to_string())
                                    });
                                })>"J'ai bien reçu ces manuels"</Bouton>
                            }.into_any(),
                        }
                    })}
                </div>
            }.into_any(),
            // Enfant majeur ou hors autorité parentale : le serveur répond « introuvable », la famille n'a rien à voir ici.
            Some(Err(ApiError::Introuvable(_))) if enfant.is_some() => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}
