//! Catalogue des formations cibles (Affelnet, Parcoursup) : ajout libre, recherche, archivage.

use ent_web_api::{FormationCibleOri, SaisieFormationOri};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;

use super::modele::{libelle_statut_formation, STATUTS_FORMATION};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Catalogue() -> impl IntoView {
    let q = RwSignal::new(String::new());
    let statut = RwSignal::new(String::new());
    let archivees = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let (q, s, a) = (q.get(), statut.get(), archivees.get());
        async move { session::client().ori_formations(&q, &s, a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let mut filtres = vec![(String::new(), "Tous les statuts".to_string())];
    filtres.extend(
        STATUTS_FORMATION
            .iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
    );
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-formations">
            <h2 id="ori-formations" class="vs-section-titre">"Formations cibles"</h2>
            <ChampTexte id="ori-form-q" libelle="Rechercher" valeur=q aide="Formation, établissement, commune ou UAI."/>
            <Selection id="ori-form-statut" libelle="Statut" valeur=statut options=filtres/>
            <Case id="ori-form-archivees" libelle="Afficher les formations archivées" coche=archivees/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune formation" message="Ajoutez les formations vers lesquelles vos élèves postulent : le catalogue national n'est pas supposé exhaustif."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|f| view! { <Formation f=f ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <NouvelleFormation ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Formation(f: FormationCibleOri, ecriture: Ecriture) -> impl IntoView {
    let (id, archive) = (f.id, f.archive);
    view! {
        <p>
            <strong>{f.libelle.clone()}</strong> ", " {f.etablissement_libelle.clone()}
            {f.commune.clone().map(|c| format!(" ({c})"))}
            {f.uai.clone().map(|u| format!(" · UAI {u}"))}
            " " <Badge libelle=libelle_statut_formation(&f.statut) ton=TonEtat::Info/>
            {f.recrutement_particulier.then(|| view! { " " <Badge libelle="Recrutement particulier" ton=TonEtat::Avertissement/> })}
            {archive.then(|| view! { " " <Badge libelle="Archivée" ton=TonEtat::Neutre/> })}
            " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_archiver_formation(id, !archive).await?;
                    Ok(if archive { "Formation restaurée.".to_string() } else { "Formation archivée.".to_string() })
                });
            })>{if archive { "Restaurer" } else { "Archiver" }}</Bouton>
        </p>
    }
}

#[component]
fn NouvelleFormation(ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let etablissement = RwSignal::new(String::new());
    let commune = RwSignal::new(String::new());
    let uai = RwSignal::new(String::new());
    let voie = RwSignal::new(String::new());
    let statut = RwSignal::new("public".to_string());
    let particulier = RwSignal::new(false);
    let options: Vec<(String, String)> = STATUTS_FORMATION
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = SaisieFormationOri {
            libelle: libelle.get_untracked(),
            code_bcn: String::new(),
            uai: uai.get_untracked(),
            etablissement_libelle: etablissement.get_untracked(),
            commune: commune.get_untracked(),
            statut: statut.get_untracked(),
            voie: voie.get_untracked(),
            recrutement_particulier: particulier.get_untracked(),
            version: 0,
        };
        ecriture.lancer(async move {
            session::client().ori_creer_formation(&s).await?;
            Ok("Formation ajoutée au catalogue.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Ajouter une formation"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ori-nf-libelle" libelle="Formation" valeur=libelle requis=true aide="Par exemple : 2de générale et technologique, CAP, BTS…"/>
                <ChampTexte id="ori-nf-etab" libelle="Établissement" valeur=etablissement requis=true/>
                <ChampTexte id="ori-nf-commune" libelle="Commune" valeur=commune/>
                <ChampTexte id="ori-nf-uai" libelle="UAI" valeur=uai aide="Sept chiffres et une lettre majuscule. Facultatif."/>
                <ChampTexte id="ori-nf-voie" libelle="Voie" valeur=voie aide="Générale, technologique, professionnelle… Facultatif."/>
                <Selection id="ori-nf-statut" libelle="Statut" valeur=statut options=options requis=true/>
                <Case id="ori-nf-part" libelle="Section ou recrutement particulier" coche=particulier/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
                </div>
            </form>
        </details>
    }
}
