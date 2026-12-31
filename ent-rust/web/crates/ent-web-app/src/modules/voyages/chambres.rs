//! Répartition des chambres d'un séjour (VOY-272) : chambres, place de chaque personne, liste à l'hébergeur.

use ent_types::voyages::{ChambreDto, PlanChambresDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Chambres(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().voyage_chambres(id).await });
    view! {
        <details>
            <summary>"Répartition des chambres (séjour)"</summary>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des chambres…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <Plan id=id plan=p ecriture=ecriture/> }.into_any(),
            }}
        </details>
    }
}

#[derive(Clone, Copy)]
struct Ligne {
    libelle: RwSignal<String>,
    capacite: RwSignal<String>,
    accessible: RwSignal<bool>,
}

fn ligne(libelle: String, capacite: i32, accessible: bool) -> Ligne {
    Ligne {
        libelle: RwSignal::new(libelle),
        capacite: RwSignal::new(capacite.to_string()),
        accessible: RwSignal::new(accessible),
    }
}

#[component]
fn Plan(id: Uuid, plan: PlanChambresDto, ecriture: Ecriture) -> impl IntoView {
    let modifiable = plan.modifiable;
    let lignes = RwSignal::new(
        plan.chambres
            .iter()
            .map(|c| ligne(c.libelle.clone(), c.capacite, c.accessible))
            .collect::<Vec<_>>(),
    );
    // Pour chaque personne, le rang de sa chambre (vide : sans chambre).
    let places: Vec<_> = plan
        .personnes
        .into_iter()
        .map(|p| {
            let rang = plan.chambres.iter().position(|c| {
                p.participant_id
                    .is_some_and(|i| c.participants.contains(&i))
                    || p.encadrant_id.is_some_and(|i| c.encadrants.contains(&i))
            });
            let choix = RwSignal::new(rang.map(|r| r.to_string()).unwrap_or_default());
            (p, choix)
        })
        .collect();
    let places = StoredValue::new(places);
    let erreur_export = RwSignal::new(None::<String>);
    let enregistrer = Callback::new(move |_| {
        let mut chambres: Vec<ChambreDto> = lignes
            .get_untracked()
            .iter()
            .map(|l| ChambreDto {
                libelle: l.libelle.get_untracked(),
                accessible: l.accessible.get_untracked(),
                capacite: l.capacite.get_untracked().trim().parse().unwrap_or(0),
                ..Default::default()
            })
            .collect();
        places.with_value(|v| {
            for (p, choix) in v {
                let rang = choix.get_untracked().parse::<usize>().ok();
                if let Some(c) = rang.and_then(|r| chambres.get_mut(r)) {
                    c.participants.extend(p.participant_id);
                    c.encadrants.extend(p.encadrant_id);
                }
            }
        });
        ecriture.lancer(async move {
            session::client()
                .voyage_chambres_enregistrer(id, chambres)
                .await
                .map(|p| {
                    let mut m = "Répartition enregistrée.".to_string();
                    for a in p.avertissements {
                        m.push(' ');
                        m.push_str(&a);
                    }
                    m
                })
        });
    });
    let exporter = Callback::new(move |_| {
        leptos::task::spawn_local(async move {
            match session::client().voyage_chambres_csv(id).await {
                Ok(octets) => {
                    if let Err(m) = crate::noyau::telechargement::enregistrer_telechargement(
                        "chambres.csv",
                        "text/csv",
                        &octets,
                    ) {
                        erreur_export.set(Some(m));
                    }
                }
                Err(e) => erreur_export.set(Some(e.message_utilisateur())),
            }
        });
    });
    view! {
        {plan.avertissements.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
        <ul class="voy-liste voy-liste--simple">
            {move || lignes.get().into_iter().enumerate().map(|(i, l)| view! {
                <li class="voy-ligne">
                    <ChampTexte id=format!("voy-ch-{i}") libelle="Chambre" valeur=l.libelle/>
                    <ChampTexte id=format!("voy-chcap-{i}") libelle="Places" valeur=l.capacite genre="number"/>
                    <label><input type="checkbox" prop:checked=move || l.accessible.get()
                        on:change=move |ev| l.accessible.set(event_target_checked(&ev))/> " Accessible"</label>
                </li>
            }).collect_view()}
        </ul>
        {modifiable.then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                lignes.update(|v| { let n = v.len() + 1; v.push(ligne(format!("Chambre {n}"), 4, false)); });
            })>"Ajouter une chambre"</Bouton>
        })}
        <ul class="voy-liste voy-liste--simple">
            {move || {
                let mut options = vec![(String::new(), "Sans chambre".to_string())];
                options.extend(lignes.get().iter().enumerate().map(|(r, l)| (r.to_string(), l.libelle.get())));
                places.with_value(|v| v.iter().enumerate().map(|(i, (p, choix))| {
                    let nom = if p.encadrant_id.is_some() { format!("{} (adulte)", p.nom) } else { p.nom.clone() };
                    view! {
                        <li class="voy-ligne">
                            <Selection id=format!("voy-place-{i}") libelle=nom valeur=*choix options=options.clone()/>
                        </li>
                    }
                }).collect_view())
            }}
        </ul>
        {modifiable.then(|| view! { <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer la répartition"</Bouton> })}
        <Bouton variante=Variante::Secondaire on_click=exporter>"Liste pour l'hébergeur (CSV)"</Bouton>
        {move || erreur_export.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}
