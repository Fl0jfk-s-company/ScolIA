//! « Repas à la cantine » (`/web/repas/famille`), socle 40, lot R4 : la famille (ou l'élève) voit semaine par semaine
//! les repas comptés, réserve, annule une réservation ou prévient qu'un repas ne sera pas pris. Le serveur juge les
//! droits et les heures limites ; l'écran n'affiche que les boutons qu'il autorise.

use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};
use ent_web_api::repas_famille::{JourRepasDto, JoursRepasEleveDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::menus::{lundi_de, ChoixSemaine};
use crate::modules::restauration_gestion::{lire_date, resume_jours, JOURS};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

/// Semaines suivantes proposées par « réserver aussi les semaines suivantes ».
const SEMAINES_REPETEES: i64 = 4;

/// « jusqu'au jeudi 3 septembre à 18 h 00 ».
fn libelle_limite(l: NaiveDateTime) -> String {
    format!(
        "Possible jusqu'au {} à {} h {:02}",
        date_longue(l.date()).to_lowercase(),
        l.hour(),
        l.minute()
    )
}

/// Les mêmes jours de la semaine, sur les semaines suivantes (le jour choisi compris).
fn jours_repetes(jour: NaiveDate) -> Vec<NaiveDate> {
    (0..=SEMAINES_REPETEES)
        .map(|n| jour + Duration::weeks(n))
        .collect()
}

fn etiquette(j: &JourRepasDto) -> (&'static str, TonEtat) {
    match (j.statut.as_str(), j.reservation_id.is_some()) {
        ("du", true) => ("Réservé", TonEtat::Ok),
        ("du", false) => ("Compté", TonEtat::Ok),
        ("non_du", _) => ("Non compté", TonEtat::Avertissement),
        ("hors_droit", _) => ("Pas de repas", TonEtat::Avertissement),
        _ => ("Non réservé", TonEtat::Neutre),
    }
}

#[component]
pub fn PageRepasFamille() -> impl IntoView {
    let ctx = session::use_session();
    // Le jour est posé après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let lundi = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| lundi.set(Some(lundi_de(aujourdhui()))));
    view! {
        <Title text="Repas à la cantine"/>
        <EnTetePage
            surtitre="Cantine".to_string()
            titre="Repas à la cantine".to_string()
            sous_titre="Ce qui est compté chaque jour, les réservations et les absences au self à signaler.".to_string()
        />
        <ChoixSemaine lundi=lundi/>
        {move || match ctx.securite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(m) if m.role == "parent" => view! { <Enfants lundi=lundi/> }.into_any(),
            Some(m) => match m.eleve_id {
                Some(id) => view! { <CalendrierEtPlats eleve=id lundi=lundi/> <JoursDeRepas eleve=id/> <crate::modules::restauration_gestion::PreferencesEtRemises eleve=id/> }.into_any(),
                None => view! { <EtatVide titre="Rien à afficher" message="Aucun dossier d'élève n'est rattaché à ce compte."/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Enfants(lundi: RwSignal<Option<NaiveDate>>) -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enfant rattaché" message="Aucun élève n'est rattaché à votre compte."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! {
                <section class="fgc-section">
                    <h2 class="vs-section-titre">{format!("{} {}", e.prenom, e.nom)}</h2>
                    <CalendrierEtPlats eleve=e.id lundi=lundi/>
                    <JoursDeRepas eleve=e.id/>
                    <crate::modules::restauration_gestion::PreferencesEtRemises eleve=e.id/>
                </section>
            }).collect_view().into_any(),
        }}
    }
}

/// Calendrier puis choix du plat : un repas retiré ou ajouté met aussitôt la liste des plats à jour.
#[component]
fn CalendrierEtPlats(eleve: Uuid, lundi: RwSignal<Option<NaiveDate>>) -> impl IntoView {
    let maj = RwSignal::new(0u32);
    view! {
        <Calendrier eleve=eleve lundi=lundi maj=maj/>
        <super::choix_r4::ChoixDuPlat eleve=eleve lundi=lundi maj=maj/>
    }
}

/// RES-122 : les jours habituels, et la demande d'en changer (la restauration décide).
#[component]
fn JoursDeRepas(eleve: Uuid) -> impl IntoView {
    let services =
        LocalResource::new(move || async move { session::client().repas_jours_eleve(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| services.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match services.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h3 class="vs-section-titre">"Jours de repas"</h3>
                {l.into_iter().map(|s| view! { <Service eleve=eleve s=s ecriture=ecriture/> }).collect_view()}
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| services.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Service(eleve: Uuid, s: JoursRepasEleveDto, ecriture: Ecriture) -> impl IntoView {
    let coches: [RwSignal<bool>; 7] = std::array::from_fn(|i| RwSignal::new(s.jours[i]));
    let date = RwSignal::new(String::new());
    Effect::new(move |_| date.set((aujourdhui() + Duration::days(1)).to_string()));
    let activite = s.activite_id;
    let ouverts = s.ouverts;
    let attente = s.demande.as_ref().map(|d| {
        format!(
            "Demande envoyée : {} à partir du {}. La restauration doit répondre.",
            resume_jours(&d.jours),
            date_longue(d.a_partir_de)
        )
    });
    view! {
        <fieldset class="fgc-section">
            <legend>{format!("{} : {}", s.service, resume_jours(&s.jours))}</legend>
            {attente.map(|t| view! { <p class="ui-liste__detail">{t}</p> })}
            <div class="fgc-actions">
                {JOURS.iter().enumerate().filter(|(i, _)| ouverts[*i]).map(|(i, n)| view! {
                    <Case id=format!("jr-{eleve}-{activite}-{i}") libelle=*n coche=coches[i]/>
                }).collect_view()}
            </div>
            <ChampTexte id=format!("jr-date-{eleve}-{activite}") libelle="À partir du" genre="date" valeur=date/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let jours: [bool; 7] = std::array::from_fn(|i| coches[i].get_untracked());
                let d = date.get_untracked();
                ecriture.lancer(async move {
                    let d = lire_date(&d).map_err(|m| ent_web_api::ApiError::Invalide(m.to_string()))?;
                    session::client().repas_demander_jours(eleve, activite, jours, d).await?;
                    Ok("Demande envoyée à la restauration.".to_string())
                })
            })>"Demander ce changement"</Bouton>
        </fieldset>
    }
}

#[component]
fn Calendrier(
    eleve: Uuid,
    lundi: RwSignal<Option<NaiveDate>>,
    maj: RwSignal<u32>,
) -> impl IntoView {
    let jours = LocalResource::new(move || {
        let l = lundi.get();
        async move {
            match l {
                Some(l) => session::client()
                    .repas_calendrier(eleve, l, l + Duration::days(6))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        jours.refetch();
        maj.update(|n| *n += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match jours.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement des repas…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| jours.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucun repas cette semaine" message="Ni repas compté ni réservation possible sur ces dates."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|j| view! { <Ligne eleve=eleve j=j ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Ligne(eleve: Uuid, j: JourRepasDto, ecriture: Ecriture) -> impl IntoView {
    let (texte, ton) = etiquette(&j);
    let (jour, activite, reservation, dispense) =
        (j.jour, j.activite_id, j.reservation_id, j.dispense_id);
    let reserver = move |jours: Vec<NaiveDate>| {
        ecriture.lancer(async move {
            let r = session::client()
                .repas_reserver(eleve, activite, &jours)
                .await?;
            let faits = r.iter().filter(|x| x.reservee).count();
            let refus: Vec<String> = r
                .iter()
                .filter(|x| !x.reservee)
                .map(|x| {
                    format!(
                        "{} : {}",
                        date_longue(x.jour),
                        x.motif.clone().unwrap_or_default()
                    )
                })
                .collect();
            Ok(if refus.is_empty() {
                format!("{faits} repas réservé(s).")
            } else {
                format!(
                    "{faits} repas réservé(s). Non réservés : {}.",
                    refus.join(" ; ")
                )
            })
        })
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} · {}", date_longue(jour), j.service)}</span>
                <span class="ui-liste__detail">{j.explication.clone()}</span>
                {j.limite.map(|l| view! { <span class="ui-liste__detail">{libelle_limite(l)}</span> })}
            </div>
            <div class="fgc-actions">
                <Badge libelle=texte ton=ton/>
                {j.peut_reserver.then(|| view! {
                    <Bouton on_click=Callback::new(move |_| reserver(vec![jour]))>"Réserver"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| reserver(jours_repetes(jour)))>
                        {format!("Réserver aussi les {SEMAINES_REPETEES} semaines suivantes")}
                    </Bouton>
                })}
                {reservation.filter(|_| j.peut_annuler_reservation).map(|id| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().repas_reservation_annuler(eleve, id).await?;
                        Ok("Réservation annulée.".to_string())
                    }))>"Annuler la réservation"</Bouton>
                })}
                {j.peut_prevenir.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().repas_prevenir_absence(eleve, activite, jour).await?;
                        Ok("La cantine est prévenue.".to_string())
                    }))>"Ne mangera pas"</Bouton>
                })}
                {dispense.filter(|_| j.peut_reprendre).map(|id| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().repas_reprendre(eleve, id).await?;
                        Ok("Le repas est de nouveau compté.".to_string())
                    }))>"Finalement, mangera"</Bouton>
                })}
            </div>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, j).expect("date")
    }

    #[test]
    fn repetition_hebdomadaire_et_limite_lisible() {
        assert_eq!(
            jours_repetes(le(1)),
            vec![le(1), le(8), le(15), le(22), le(29)]
        );
        let l = le(1).and_hms_opt(9, 30, 0).expect("heure");
        assert!(
            libelle_limite(l).ends_with("à 9 h 30"),
            "{}",
            libelle_limite(l)
        );
    }
}
