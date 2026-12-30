//! Salles (socle 19, lot AG3) : planning de la semaine, réservation (série, collègue, déplacement),
//! recherche d'une salle libre, mes réservations, demandes à valider et réglages.
//!
//! Aucune règle ici : le serveur décide des droits, des conflits (il les dit par nom et par date), des
//! salles de classe libérées par un cours supprimé (D-058, jamais le motif d'absence) et de la validation
//! éventuelle. La date du jour n'est posée qu'après l'hydratation.

use chrono::{Duration, NaiveDate};
use ent_types::agenda::{
    ContexteLieux, DecisionReservation, LieuResume, PlanningSalle, RechercheSalle, ReservationVue,
    SalleDispo,
};
use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    composer_reservation, libelle_statut_reservation, lundi_de, ton_statut_reservation,
    SaisieReservation,
};
use super::salles_actions::{Actions, DialoguesReservation};
use super::salles_formulaire::{Formulaire, FormulaireReservation};
use super::salles_grille::GrilleSalle;
use super::salles_reglages::ReglagesSalles;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageSalles() -> impl IntoView {
    let formulaire = Formulaire::nouveau();
    let planning_salle = RwSignal::new(String::new());
    let lundi = RwSignal::new(None::<NaiveDate>);
    let rechargement = RwSignal::new(0u32);
    let du = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| {
        let j = aujourdhui();
        du.set(Some(j));
        lundi.set(Some(lundi_de(j)));
        if formulaire.jour.get_untracked().is_empty() {
            formulaire.jour.set((j + Duration::days(1)).to_string());
        }
    });
    let recharger = Callback::new(move |_| rechargement.update(|n| *n += 1));
    let ecriture = Ecriture::nouveau(recharger);
    let actions = Actions::nouveau();

    let base: LocalResource<Result<(Vec<LieuResume>, ContexteLieux), ApiError>> =
        LocalResource::new(move || {
            let _ = rechargement.get();
            async move {
                let c = session::client();
                Ok((c.agenda_lieux().await?, c.agenda_contexte_lieux().await?))
            }
        });
    // Première salle réservable affichée d'emblée.
    Effect::new(move |_| {
        if let Some(Ok((l, _))) = base.get() {
            if planning_salle.get_untracked().is_empty() {
                let choisie = l.iter().find(|s| s.mode != "jamais").or_else(|| l.first());
                if let Some(s) = choisie {
                    planning_salle.set(s.salle_id.to_string());
                }
            }
        }
    });
    let planning: LocalResource<Result<Option<PlanningSalle>, ApiError>> =
        LocalResource::new(move || {
            let _ = rechargement.get();
            let salle = Uuid::parse_str(&planning_salle.get()).ok();
            let lundi = lundi.get();
            async move {
                match (salle, lundi) {
                    (Some(s), Some(l)) => session::client()
                        .agenda_planning_salle(s, l, l + Duration::days(6))
                        .await
                        .map(Some),
                    _ => Ok(None),
                }
            }
        });
    let miennes: LocalResource<Result<Vec<ReservationVue>, ApiError>> =
        LocalResource::new(move || {
            let _ = rechargement.get();
            let d = du.get();
            async move {
                match d {
                    None => Ok(vec![]),
                    Some(d) => {
                        session::client()
                            .agenda_mes_reservations(d, d + Duration::days(90))
                            .await
                    }
                }
            }
        });

    view! {
        <Title text="Réserver une salle"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Réserver une salle".to_string()
            sous_titre="Toutes les salles, classes comprises : un cours prime toujours ; une salle dont le cours est supprimé est proposée.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <DialoguesReservation actions=actions formulaire=formulaire ecriture=ecriture/>
        {move || match base.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des salles…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| base.refetch())/>
            }.into_any(),
            Some(Ok((lieux, contexte))) => {
                let (l1, l2, l3) = (lieux.clone(), lieux.clone(), lieux);
                let (c1, c2) = (contexte.clone(), contexte);
                view! {
                    <GrilleSalle formulaire=formulaire actions=actions lieux=l1 salle=planning_salle lundi=lundi planning=planning/>
                    {move || match planning.get() {
                        Some(Ok(Some(p))) => Some(view! { <super::affichette::Affichette planning=p/> }),
                        _ => None,
                    }}
                    <FormulaireReservation formulaire=formulaire ecriture=ecriture lieux=l2 contexte=c1.clone()/>
                    <RechercheLibre formulaire=formulaire/>
                    <AValider demandes=c2.a_valider.clone() ecriture=ecriture/>
                    {c2.peut_parametrer.then(|| view! {
                        <ReglagesSalles ecriture=ecriture lieux=l3 contexte=c2/>
                    })}
                }.into_any()
            }
        }}
        <h2>"Mes réservations"</h2>
        {move || match miennes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| miennes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune réservation à venir".to_string() message="Vos réservations des 90 prochains jours apparaissent ici.".to_string()/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="agd-reservations">
                    {l.into_iter().map(|r| ligne_reservation(r, formulaire, ecriture, actions)).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

fn resume(r: &ReservationVue) -> String {
    format!(
        " · {} · {}–{} · {}",
        r.jour.format("%d/%m/%Y"),
        r.heure_debut.format("%H:%M"),
        r.heure_fin.format("%H:%M"),
        r.intitule
    )
}

fn ligne_reservation(
    r: ReservationVue,
    f: Formulaire,
    ecriture: Ecriture,
    actions: Actions,
) -> impl IntoView {
    let en_serie = r.serie_id.is_some();
    let bouton = |libelle: &'static str, variante: Variante, action: Callback<()>| {
        view! {
            <Bouton
                variante=variante
                taille=Taille::Compacte
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| action.run(()))
            >
                {libelle}
            </Bouton>
        }
    };
    let (r1, r2, r3) = (r.clone(), r.clone(), r.clone());
    let (r4, r5) = (r.clone(), r.clone());
    view! {
        <li>
            <strong>{r.salle_libelle.clone()}</strong>
            {resume(&r)}
            {r.pour_nom.clone().map(|n| format!(" · pour {n}"))}
            <Badge ton=ton_statut_reservation(&r.statut) libelle=libelle_statut_reservation(&r.statut)/>
            {r.motif_decision.clone().map(|m| format!(" ({m})"))}
            {r.modifiable.then(|| view! {
                {bouton("Modifier", Variante::Secondaire, Callback::new(move |_| f.reprendre(&r1, true, false)))}
                {en_serie.then(|| bouton("Modifier la série", Variante::Secondaire, Callback::new(move |_| f.reprendre(&r2, true, true))))}
                {bouton("Annuler", Variante::Danger, Callback::new(move |_| actions.demander_annulation(r4.clone(), false)))}
                {en_serie.then(|| bouton("Annuler la série", Variante::Danger, Callback::new(move |_| actions.demander_annulation(r5.clone(), true))))}
            })}
            {bouton("Réserver à nouveau", Variante::Secondaire, Callback::new(move |_| f.reprendre(&r3, false, false)))}
        </li>
    }
}

/// Salles libres sur un créneau : la salle choisie remplit le formulaire.
#[component]
fn RechercheLibre(formulaire: Formulaire) -> impl IntoView {
    let f = formulaire;
    let recherche = RwSignal::new(None::<RechercheSalle>);
    let erreur = RwSignal::new(None::<String>);
    let salles: LocalResource<Result<Vec<SalleDispo>, ApiError>> = LocalResource::new(move || {
        let q = recherche.get();
        async move {
            match q {
                None => Ok(vec![]),
                Some(q) => session::client().agenda_rechercher_salles(&q).await,
            }
        }
    });
    let chercher = move |_| {
        let (j, hd, hf) = (
            f.jour.get_untracked(),
            f.debut.get_untracked(),
            f.fin.get_untracked(),
        );
        match composer_reservation(&SaisieReservation {
            salle_id: Uuid::nil(),
            jour: &j,
            heure_debut: &hd,
            heure_fin: &hf,
            intitule: "-",
            commentaire: "",
        }) {
            Err(m) => erreur.set(Some(m)),
            Ok(n) => {
                erreur.set(None);
                recherche.set(Some(RechercheSalle {
                    jour: n.jour,
                    heure_debut: n.heure_debut,
                    heure_fin: n.heure_fin,
                    capacite_min: None,
                    type_salle: None,
                }));
            }
        }
    };
    view! {
        <section aria-label="Salles libres">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(chercher)>
                "Chercher une salle libre sur ce créneau"
            </Bouton>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            {move || match salles.get() {
                None => view! { <Squelette lignes=3 libelle="Recherche des salles…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/>
                }.into_any(),
                Some(Ok(_)) if recherche.get().is_none() => ().into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune salle libre sur ce créneau".to_string() message="Essayez une autre heure ou un autre jour.".to_string()/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="agd-salles-liste">
                        {l.into_iter().map(|s| {
                            let id = s.salle_id;
                            view! {
                                <li class="agd-salle">
                                    <strong>{s.libelle.clone()}</strong>
                                    {s.capacite.map(|c| format!(" · {c} places"))}
                                    {s.raison_libre.clone().map(|r| view! { <Badge libelle=r/> })}
                                    {(s.mode == "sur_validation").then(|| view! { <Badge libelle="Sur validation"/> })}
                                    <Bouton
                                        variante=Variante::Secondaire
                                        taille=Taille::Compacte
                                        on_click=Callback::new(move |_| {
                                            f.edition.set(None);
                                            f.salle.set(id.to_string());
                                            f.montrer();
                                        })
                                    >
                                        "Choisir"
                                    </Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Demandes en attente dont le lecteur est le valideur.
#[component]
fn AValider(demandes: Vec<ReservationVue>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    (!demandes.is_empty()).then(|| {
        view! {
            <section aria-labelledby="sal-a-valider">
                <h2 id="sal-a-valider">"Demandes à valider"</h2>
                <ChampTexte id="sal-motif" libelle="Motif (obligatoire pour refuser)" valeur=motif/>
                <ul class="agd-reservations">
                    {demandes.into_iter().map(|r| {
                        let id = r.id;
                        let decider = move |accepter: bool| {
                            let m = motif.get_untracked().trim().to_string();
                            ecriture.lancer(async move {
                                let d = DecisionReservation { accepter, motif: (!m.is_empty()).then_some(m) };
                                session::client().agenda_decider_reservation(id, &d).await?;
                                Ok(if accepter { "Demande acceptée." } else { "Demande refusée." }.to_string())
                            });
                        };
                        view! {
                            <li>
                                <strong>{r.salle_libelle.clone()}</strong>
                                {resume(&r)}
                                {r.demandeur_nom.clone().map(|n| format!(" · demandé par {n}"))}
                                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                                <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        }
    })
}
