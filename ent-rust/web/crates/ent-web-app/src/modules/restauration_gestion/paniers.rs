//! Écran « Paniers et commandes » (lot R8) : paniers famille du jour, commandes de groupe (examen, réunion…) et
//! commandes de sortie reçues du module voyages (sans aucun nom).

use chrono::Duration;
use ent_web_api::repas_gestion::{CommandeGroupeSaisieDto, CommandeSortieRecueDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::{libelle, lire_date, options};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PagePaniersRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Paniers et commandes"/>
        <EnTetePage surtitre="Restauration".to_string() titre="Paniers et commandes".to_string()
            sous_titre="Les repas hors du self : paniers des familles, groupes et sorties.".to_string()/>
        {move || {
            let gerer = moteur.get().peut_gerer_repas();
            let demandeur = ctx.securite.get().is_some_and(|m| matches!(m.role.as_str(), "direction" | "administratif" | "admin"));
            let servir = moteur.get().peut_scanner_repas();
            if !(servir || demandeur) {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la restauration, à la direction et au secrétariat."/> }.into_any();
            }
            // Au self sans la gestion : remettre les paniers, sans les sorties ni les commandes.
            view! {
                {servir.then(|| view! { <SectionPaniers/> })}
                {gerer.then(|| view! { <SectionSorties/> })}
                {(gerer || demandeur).then(|| view! { <SectionCommandes gerer=gerer/> })}
            }.into_any()
        }}
    }
}

#[component]
fn SectionPaniers() -> impl IntoView {
    let paniers = LocalResource::new(|| async { session::client().repas_paniers().await });
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    let service = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| paniers.refetch()));
    let remettre = move |eleve: Uuid| {
        let Ok(a) = Uuid::parse_str(service.get_untracked().trim()) else {
            ecriture
                .erreur
                .set(Some("Choisissez d'abord le service.".to_string()));
            return;
        };
        ecriture.lancer(async move {
            session::client().repas_panier_remettre(eleve, a).await?;
            Ok("Panier noté.".to_string())
        });
    };
    view! {
        <section class="classe-section">
            <h2>"Paniers des familles attendus aujourd'hui"</h2>
            {move || match activites.get() {
                Some(Ok(a)) => {
                    let mut o = vec![(String::new(), "Choisir le service".to_string())];
                    o.extend(a.iter().map(|a| (a.id.to_string(), a.libelle.clone())));
                    view! { <Selection id="panier-service" libelle="Service" valeur=service options=o/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Services…"/> }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
            {move || match paniers.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| paniers.refetch())/> }.into_any(),
                Some(Ok(p)) if p.sante_desactivee => view! {
                    <Alerte niveau=Niveau::Avertissement titre="Consignes alimentaires non gérées dans ScolIA : la liste de l'infirmerie fait foi."/>
                }.into_any(),
                Some(Ok(p)) if p.attendus.is_empty() => view! { <p class="texte-attenue">"Aucun panier attendu."</p> }.into_any(),
                Some(Ok(p)) => view! {
                    <p>{format!("{} panier(s) attendu(s).", p.attendus.len())}</p>
                    <ul class="ui-liste">
                        {p.attendus.into_iter().map(|e| {
                            let id = e.eleve_id;
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {} ({})", e.prenom, e.nom, e.classe.clone().unwrap_or_default())}</span>
                                        {e.remis.then(|| view! { <Badge libelle="Remis".to_string() ton=TonEtat::Ok/> })}
                                        {(!e.remis).then(|| view! { <Bouton on_click=Callback::new(move |_| remettre(id))>"Panier remis"</Bouton> })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// « 24 panier sans porc ».
fn lignes_sortie(c: &CommandeSortieRecueDto) -> Vec<String> {
    c.lignes
        .iter()
        .map(|l| {
            format!(
                "{} : {} {} ({})",
                date_longue(l.jour),
                l.quantite,
                l.categorie.replace('_', " "),
                l.variante.replace('_', " ")
            )
        })
        .collect()
}

#[component]
fn SectionSorties() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        let d = aujourdhui();
        session::client()
            .repas_commandes_sorties(d, d + Duration::days(60))
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="classe-section">
            <h2>"Commandes des sorties (deux mois)"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune commande."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| {
                            let (id, numero) = (c.commande_id, c.numero_avis);
                            let lignes = lignes_sortie(&c);
                            let lieu = format!("{} {}", c.livraison_heure.map(|h| h.format("%H:%M").to_string()).unwrap_or_default(), c.livraison_lieu.clone().unwrap_or_default());
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{c.sortie.clone()}</span>
                                        <span class="ui-liste__detail">{lieu}</span>
                                        {lignes.into_iter().map(|x| view! { <span class="ui-liste__detail">{x}</span> }).collect_view()}
                                        {c.annulee.then(|| view! { <Badge libelle="Annulée".to_string() ton=TonEtat::Mal/> })}
                                        {c.modification_en_cours.then(|| view! { <Badge libelle="Modification à venir".to_string() ton=TonEtat::Avertissement/> })}
                                        {c.confirmee.then(|| view! { <Badge libelle="Réception confirmée".to_string() ton=TonEtat::Ok/> })}
                                        {(!c.confirmee).then(|| view! {
                                            <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().repas_commande_sortie_confirmer(id, numero).await?;
                                                Ok("Réception confirmée.".to_string())
                                            }))>"Confirmer la réception"</Bouton>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SectionCommandes(gerer: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async {
        let d = aujourdhui();
        session::client()
            .repas_commandes_groupe(d, d + Duration::days(90))
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let jour = RwSignal::new(String::new());
    let nature = RwSignal::new("panier".to_string());
    let motif = RwSignal::new("examen".to_string());
    let libelle_c = RwSignal::new(String::new());
    let nombre = RwSignal::new(String::new());
    let vege = RwSignal::new("0".to_string());
    let porc = RwSignal::new("0".to_string());
    let centre = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        let entier = |s: RwSignal<String>| s.get_untracked().trim().parse::<i32>().ok();
        let (Ok(j), Some(n), Some(v), Some(p)) = (
            lire_date(&jour.get_untracked()),
            entier(nombre),
            entier(vege),
            entier(porc),
        ) else {
            erreur.set(Some("Indiquez le jour et des nombres entiers.".to_string()));
            return;
        };
        erreur.set(None);
        let c = CommandeGroupeSaisieDto {
            jour: j,
            nature: nature.get_untracked(),
            motif: motif.get_untracked(),
            libelle: libelle_c.get_untracked(),
            nombre: n,
            nb_vegetarien: v,
            nb_sans_porc: p,
            centre_cout: Some(centre.get_untracked()).filter(|s| !s.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().repas_commande_groupe_creer(&c).await?;
            libelle_c.set(String::new());
            Ok("Commande enregistrée.".to_string())
        });
    });
    view! {
        <section class="classe-section">
            <h2>"Commandes de groupe (trois mois)"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune commande."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| {
                            let id = c.id;
                            let statut = c.statut.clone();
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} · {}", date_longue(c.jour), c.libelle)}</span>
                                        <span class="ui-liste__detail">{format!(
                                            "{} : {} ({} végétariens, {} sans porc) · {} · {}",
                                            libelle(&c.nature), c.nombre, c.nb_vegetarien, c.nb_sans_porc, libelle(&c.motif), libelle(&c.statut))}</span>
                                        {(gerer && statut == "demandee").then(|| view! {
                                            <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().repas_commande_groupe_statut(id, true).await?;
                                                Ok("Commande confirmée.".to_string())
                                            }))>"Confirmer"</Bouton>
                                        })}
                                        {(statut != "annulee").then(|| view! {
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().repas_commande_groupe_statut(id, false).await?;
                                                Ok("Commande annulée.".to_string())
                                            }))>"Annuler"</Bouton>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Nouvelle commande"</h3>
            <ChampTexte id="cmd-jour" libelle="Jour" genre="date" valeur=jour erreur=Signal::derive(move || erreur.get())/>
            <Selection id="cmd-nature" libelle="Service" valeur=nature options=options(&["panier", "sur_place"])/>
            <Selection id="cmd-motif" libelle="Motif" valeur=motif
                options=options(&["examen", "journee_banalisee", "reunion", "jury", "autre"])/>
            <ChampTexte id="cmd-libelle" libelle="Libellé (groupe, réunion)" valeur=libelle_c requis=true/>
            <ChampTexte id="cmd-nombre" libelle="Nombre de repas" genre="number" valeur=nombre requis=true/>
            <ChampTexte id="cmd-vege" libelle="dont végétariens" genre="number" valeur=vege/>
            <ChampTexte id="cmd-porc" libelle="dont sans porc" genre="number" valeur=porc/>
            <ChampTexte id="cmd-centre" libelle="Imputation (facultatif)" valeur=centre/>
            <Bouton on_click=creer>"Commander"</Bouton>
        </section>
    }
}
