//! **À traiter** (socle 41, lot I3) : absences annoncées et sorties demandées de l'internat, à décider par le CPE ou à
//! arbitrer par la direction. Page `/web/internat/demandes`, lecture `internat.lire`.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/absences/a-traiter`, `/internat/sorties/a-traiter`, décision
//! et arbitrage de chacune. L'écran propose les gestes selon l'état renvoyé ; le serveur reste juge (qui décide, qui
//! tranche, protégé jamais nommé). Un refus porte un motif que la famille lit.

use ent_types::internat_sorties::{AbsenceDto, DecisionDto, SortieDto, TrancheDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::modele_demandes::{
    est_arbitrage, gestes_absence, gestes_sortie, libelle_statut_absence, libelle_statut_sortie,
    libelle_type_sortie, motif_pour, nom_eleve, quand, ton_statut, Geste,
};

#[component]
pub fn PageDemandesInternat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let absences = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_absences_a_traiter().await }
    });
    let sorties = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_sorties_a_traiter().await }
    });
    view! {
        <Title text="Internat : à traiter"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Absences et sorties à traiter".to_string()
            sous_titre="Les demandes des familles qui attendent une décision. Un refus s'accompagne d'un motif que la famille lit.".to_string()
        />
        <section class="classe-section" aria-labelledby="int-abs">
            <h2 id="int-abs">"Absences"</h2>
            {move || match absences.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des absences…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| absences.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune absence n'attend de décision."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| view! { <LigneAbsence absence=a version=version/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="classe-section" aria-labelledby="int-sor">
            <h2 id="int-sor">"Sorties"</h2>
            {move || match sorties.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des sorties…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sorties.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune sortie n'attend de décision."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| view! { <LigneSortie sortie=s version=version/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Gestes et motif d'une demande : un seul formulaire de motif par ligne, partagé par ses gestes.
#[component]
fn Gestes(id: Uuid, gestes: Vec<Geste>, sortie: bool, version: RwSignal<u32>) -> impl IntoView {
    if gestes.is_empty() {
        return view! {
            <p class="texte-attenue">"Rien à décider ici : la demande suit son cours."</p>
        }
        .into_any();
    }
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let agir = move |code: &'static str, libelle: &'static str, refus: bool| {
        let texte = match motif_pour(refus, &motif.get_untracked()) {
            Ok(t) => t,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let c = session::client();
            if est_arbitrage(code) {
                let corps = TrancheDto {
                    decision: code.to_string(),
                    motif_texte: texte,
                };
                if sortie {
                    c.internat_trancher_sortie(id, &corps).await?;
                } else {
                    c.internat_trancher_absence(id, &corps).await?;
                }
            } else {
                let corps = DecisionDto {
                    decision: code.to_string(),
                    motif_texte: texte,
                };
                if sortie {
                    c.internat_decider_sortie(id, &corps).await?;
                } else {
                    c.internat_decider_absence(id, &corps).await?;
                }
            }
            Ok(format!("Décision enregistrée : {libelle}."))
        });
    };
    view! {
        <ChampTexte id=format!("motif-{id}") libelle="Motif (obligatoire pour un refus)" valeur=motif
            erreur=Signal::derive(move || erreur.get())/>
        <div class="ui-liste__actions" role="group" aria-label="Décider">
            {gestes.into_iter().map(|(code, libelle, refus)| view! {
                <Bouton
                    variante=if refus { Variante::Secondaire } else { Variante::Primaire }
                    desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| agir(code, libelle, refus))>
                    {libelle}
                </Bouton>
            }).collect_view()}
        </div>
        <RetourEcriture ecriture=ecriture/>
    }
    .into_any()
}

#[component]
fn LigneAbsence(absence: AbsenceDto, version: RwSignal<u32>) -> impl IntoView {
    let nom = nom_eleve(&absence.prenom, &absence.nom, absence.protege);
    let periode = if absence.du_nuit == absence.au_nuit {
        format!("Nuit du {}", absence.du_nuit.format("%d/%m/%Y"))
    } else {
        format!(
            "Du {} au {}",
            absence.du_nuit.format("%d/%m/%Y"),
            absence.au_nuit.format("%d/%m/%Y")
        )
    };
    let gestes = gestes_absence(&absence);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom}</span>
                <span class="ui-liste__detail">{periode}</span>
                <span class="ui-liste__detail">
                    <Badge libelle=libelle_statut_absence(&absence.statut) ton=ton_statut(&absence.statut)/>
                </span>
                {absence.tardive.then(|| view! {
                    <span class="ui-liste__detail">"Annonce faite après l'heure limite : le CPE décide."</span>
                })}
                {absence.opposition.then(|| view! {
                    <span class="ui-liste__detail">"Un titulaire s'oppose : la direction tranche."</span>
                })}
                {absence.retour_prevu.map(|r| view! {
                    <span class="ui-liste__detail">{format!("Retour prévu le {}", quand(r))}</span>
                })}
            </div>
            <Gestes id=absence.id gestes=gestes sortie=false version=version/>
        </li>
    }
}

#[component]
fn LigneSortie(sortie: SortieDto, version: RwSignal<u32>) -> impl IntoView {
    let nom = nom_eleve(&sortie.prenom, &sortie.nom, sortie.protege);
    let gestes = gestes_sortie(&sortie);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom}</span>
                <span class="ui-liste__detail">{libelle_type_sortie(&sortie.type_code)}</span>
                <span class="ui-liste__detail">
                    {format!("Du {} au {}", quand(sortie.debut), quand(sortie.fin_ajustee))}
                </span>
                <span class="ui-liste__detail">
                    <Badge libelle=libelle_statut_sortie(&sortie.statut) ton=ton_statut(&sortie.statut)/>
                </span>
                {sortie.retard_demande.map(|r| view! {
                    <span class="ui-liste__detail">{format!("Retour demandé en retard : {}", quand(r))}</span>
                })}
                {sortie.opposition.then(|| view! {
                    <span class="ui-liste__detail">"Un titulaire s'oppose : la direction tranche."</span>
                })}
            </div>
            <Gestes id=sortie.id gestes=gestes sortie=true version=version/>
        </li>
    }
}
