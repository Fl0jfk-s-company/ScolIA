//! Conservation des pièces d'une absence : gel contentieux (ABP-163), effacement à la demande (ABP-161),
//! confidentialité renforcée (ABP-164) et liste des effacements à venir (ABP-162). Le serveur décide des droits.

use chrono::NaiveDate;
use ent_types::absences_personnels::PoserGelBody;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, LienBouton, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::GardePersonnel;
use super::modele_conservation::{libelle_gel, libelle_purge, MOTIFS_PURGE};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PagePurgesAVenir() -> impl IntoView {
    view! {
        <Title text="Conservation des absences"/>
        <GardePersonnel titre="Conservation des absences" sous_titre="Les pièces qui seront effacées, et celles qu'un gel retient.">
            <Purges/>
        </GardePersonnel>
    }
}

#[component]
fn Purges() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().absp_purges_a_venir().await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des effacements à venir…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun effacement prévu" message="Aucune pièce d'absence n'arrive à échéance."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|p| {
                        let href = format!("/web/personnel/absences/{}", p.absence_id);
                        view! {
                            <li class="ui-liste__element">
                                <p>{libelle_purge(&p)}</p>
                                <LienBouton href=href variante=Variante::Secondaire>"Ouvrir l'absence"</LienBouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn OngletConservation(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let gels = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().absp_gels(id).await }
    });
    let pieces = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().absp_pieces(id).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Confidentialite id=id ecriture=ecriture/>
        <section class="absp-section" aria-labelledby="absp-gels">
            <h3 id="absp-gels" class="vs-section-titre">"Gels de conservation"</h3>
            {move || match gels.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des gels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| gels.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun gel."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|g| {
                            let (gel, actif, texte) = (g.id, g.leve_le.is_none(), libelle_gel(&g));
                            view! {
                                <li class="ui-liste__element">
                                    <p>{texte}</p>
                                    {actif.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().absp_lever_gel(id, gel).await?;
                                                Ok("Gel levé.".to_string())
                                            });
                                        })>"Lever le gel"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <PoserGel id=id ecriture=ecriture/>
        </section>
        <section class="absp-section" aria-labelledby="absp-purge">
            <h3 id="absp-purge" class="vs-section-titre">"Effacer une pièce"</h3>
            {move || match pieces.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des pièces…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let restantes: Vec<(Uuid, String)> = l.into_iter()
                        .filter(|p| p.etat != "purgee")
                        .map(|p| (p.id, format!("{} ({})", p.type_piece, p.etat)))
                        .collect();
                    if restantes.is_empty() {
                        view! { <p class="texte-attenue">"Aucune pièce à effacer."</p> }.into_any()
                    } else {
                        view! { <Purger id=id pieces=restantes ecriture=ecriture/> }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn Confidentialite(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let poser = move |renforcee: bool| {
        ecriture.lancer(async move {
            session::client()
                .absp_confidentialite(id, renforcee)
                .await?;
            Ok(if renforcee {
                "Confidentialité renforcée."
            } else {
                "Confidentialité normale."
            }
            .to_string())
        });
    };
    view! {
        <section class="absp-section" aria-labelledby="absp-confidentialite">
            <h3 id="absp-confidentialite" class="vs-section-titre">"Confidentialité"</h3>
            <p class="texte-attenue">"Renforcée : ceux qui organisent voient les séances à couvrir, mais plus le nom. L'état se lit dans l'historique."</p>
            <p class="absp-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| poser(true))>"Renforcer"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| poser(false))>"Revenir à la normale"</Bouton>
            </p>
        </section>
    }
}

#[component]
fn PoserGel(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    Effect::new(move |_| du.set(aujourdhui().to_string()));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let lire = |s: String| NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok();
        let Some(debut) = lire(du.get_untracked()) else {
            erreur.set(Some("Indiquez la date de début du gel.".into()));
            return;
        };
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            erreur.set(Some("Indiquez le motif du gel.".into()));
            return;
        }
        erreur.set(None);
        let corps = PoserGelBody {
            motif: m,
            du: debut,
            au: lire(au.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().absp_poser_gel(id, &corps).await?;
            Ok("Gel posé : les pièces ne seront pas effacées.".to_string())
        });
    };
    view! {
        <form class="absp-formulaire" on:submit=envoyer novalidate=true>
            <ChampTexte id="absp-gel-motif" libelle="Motif (contentieux, réquisition…)" valeur=motif requis=true/>
            <ChampTexte id="absp-gel-du" libelle="À partir du" genre="date" valeur=du requis=true/>
            <ChampTexte id="absp-gel-au" libelle="Jusqu'au (vide : sans fin)" genre="date" valeur=au/>
            {move || erreur.get().map(|e| view! { <p class="absp-erreur" role="alert">{e}</p> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Poser le gel"</Bouton>
        </form>
    }
}

#[component]
fn Purger(id: Uuid, pieces: Vec<(Uuid, String)>, ecriture: Ecriture) -> impl IntoView {
    let piece = RwSignal::new(String::new());
    let motif = RwSignal::new("demande_agent".to_string());
    let confirme = RwSignal::new(false);
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(pieces.into_iter().map(|(i, t)| (i.to_string(), t)));
    let motifs: Vec<(String, String)> = MOTIFS_PURGE
        .iter()
        .map(|(c, t)| ((*c).to_string(), (*t).to_string()))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(p) = Uuid::parse_str(&piece.get_untracked()) else {
            ecriture.manque("Choisissez une pièce.");
            return;
        };
        if !confirme.get_untracked() {
            confirme.set(true);
            return;
        }
        confirme.set(false);
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().absp_purger_piece(id, p, &m).await?;
            Ok("Fichier effacé.".to_string())
        });
    };
    view! {
        <form class="absp-formulaire" on:submit=envoyer novalidate=true>
            <Selection id="absp-purge-piece" libelle="Pièce" valeur=piece options=options/>
            <Selection id="absp-purge-motif" libelle="Motif" valeur=motif options=motifs/>
            {move || confirme.get().then(|| view! {
                <p class="absp-erreur" role="alert">"L'effacement est définitif. Appuyez à nouveau pour confirmer."</p>
            })}
            <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>"Effacer le fichier"</Bouton>
        </form>
    }
}
