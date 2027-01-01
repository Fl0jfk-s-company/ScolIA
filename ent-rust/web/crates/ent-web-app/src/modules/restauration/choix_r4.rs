//! Choix du plat de la veille (RES-144), nombre de choix par plat pour la cuisine et indisponibilités de la
//! réservation, qui repoussent les heures limites (RES-111). Le serveur juge les droits et les délais.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use ent_web_api::repas_famille::ChoixJourDto;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub(super) fn ChoixDuPlat(
    eleve: Uuid,
    lundi: RwSignal<Option<NaiveDate>>,
    maj: RwSignal<u32>,
) -> impl IntoView {
    let choix = LocalResource::new(move || {
        let l = lundi.get();
        maj.track();
        async move {
            match l {
                Some(l) => session::client()
                    .repas_choix(eleve, l, l + Duration::days(6))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| choix.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match choix.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| choix.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if !l.is_empty() => view! {
                <h3 class="vs-section-titre">"Choisir son plat"</h3>
                <ul class="ui-liste">
                    {l.into_iter().map(|c| view! { <UnChoix c=c eleve=eleve ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn UnChoix(c: ChoixJourDto, eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let actuel = c.choisi.unwrap_or(c.defaut);
    let valeur = RwSignal::new(actuel.to_string());
    let options: Vec<(String, String)> = c
        .plats
        .iter()
        .map(|p| {
            let defaut = if p.id == c.defaut {
                " (par défaut)"
            } else {
                ""
            };
            let veg = if p.vegetarien { ", végétarien" } else { "" };
            (p.id.to_string(), format!("{}{veg}{defaut}", p.libelle))
        })
        .collect();
    let (activite, jour, modifiable) = (c.activite_id, c.jour, c.modifiable);
    let nom = options
        .iter()
        .find(|(id, _)| *id == actuel.to_string())
        .map(|(_, l)| l.clone())
        .unwrap_or_default();
    let enregistrer = Callback::new(move |_| {
        let Ok(plat) = Uuid::parse_str(&valeur.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .repas_choisir(eleve, activite, jour, plat)
                .await?;
            Ok("Choix enregistré.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__titre">{format!("{}, {}", date_longue(c.jour), c.service)}</span>
            {if modifiable {
                view! {
                    <Selection id=format!("plat-{eleve}-{activite}-{jour}") libelle="Plat" valeur=valeur options=options/>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=enregistrer>"Choisir"</Bouton>
                    <span class="texte-attenue">{format!("Modifiable jusqu'au {}", c.limite.format("%d/%m à %H h %M"))}</span>
                }.into_any()
            } else {
                view! { <span class="texte-attenue">{nom}</span> }.into_any()
            }}
        </li>
    }
}

#[component]
pub(super) fn ChoixCuisine(activite: Uuid, jour: NaiveDate) -> impl IntoView {
    let plats = LocalResource::new(move || async move {
        session::client()
            .repas_choix_previsions(activite, jour)
            .await
    });
    view! {
        {move || match plats.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plats.refetch())/> }.into_any(),
            Some(Ok(l)) if l.len() > 1 => view! {
                <section class="classe-section">
                    <h2 class="vs-section-titre">"Choix du plat"</h2>
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="ui-liste__element">
                                <span class="ui-liste__titre">{p.libelle}</span>
                                <span class="texte-attenue">{if p.par_defaut {
                                    format!("{} choix, plat de ceux qui n'ont rien choisi", p.nb_choix)
                                } else {
                                    format!("{} choix", p.nb_choix)
                                }}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            None => view! { <Squelette lignes=2 libelle="Chargement des choix…"/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

fn instant(t: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(t.trim(), "%Y-%m-%dT%H:%M").ok()
}

#[component]
pub(super) fn Pannes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().repas_indisponibilites().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let (debut, fin, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let declarer = Callback::new(move |_| {
        let (Some(d), Some(f)) = (
            instant(&debut.get_untracked()),
            instant(&fin.get_untracked()),
        ) else {
            return;
        };
        let m = motif.get_untracked();
        ecriture.lancer_unique("Vérifiez la liste avant de recommencer.", async move {
            session::client()
                .repas_declarer_indisponibilite(d, f, &m)
                .await?;
            motif.set(String::new());
            Ok(
                "Indisponibilité enregistrée : les heures limites sont repoussées d'autant."
                    .to_string(),
            )
        });
    });
    view! {
        <section class="classe-section">
            <h2 class="vs-section-titre">"Réservation indisponible"</h2>
            <p class="texte-attenue">"Après une panne, les familles gardent le même temps pour réserver et choisir."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || liste.get().and_then(Result::ok).map(|l| view! {
                <ul class="ui-liste">
                    {l.into_iter().take(5).map(|i| view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__titre">{i.motif}</span>
                            <span class="texte-attenue">{format!("du {} au {}", i.debut.format("%d/%m %H:%M"), i.fin.format("%d/%m %H:%M"))}</span>
                        </li>
                    }).collect_view()}
                </ul>
            })}
            <ChampTexte id="panne-debut" libelle="Début" genre="datetime-local" valeur=debut/>
            <ChampTexte id="panne-fin" libelle="Fin" genre="datetime-local" valeur=fin/>
            <ChampTexte id="panne-motif" libelle="Ce qui s'est passé" valeur=motif/>
            <Bouton desactive=Signal::derive(move || ecriture.en_cours.get() || motif.get().trim().is_empty() || instant(&debut.get()).is_none() || instant(&fin.get()).is_none())
                on_click=declarer>"Déclarer"</Bouton>
        </section>
    }
}
