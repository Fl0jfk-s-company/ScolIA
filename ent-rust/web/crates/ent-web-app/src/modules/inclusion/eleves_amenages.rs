//! « Mes élèves à aménagement » (socle 35, W2) : `/web/inclusion/mes-eleves`. Les élèves de mes classes qui ont des
//! mesures en vigueur (libellés du catalogue : ni dispositif, ni piste, ni diagnostic), non lus d'abord. Prendre
//! connaissance des mesures d'un élève **vaut accusé de lecture** : il est enregistré, d'où une confirmation avant.
//! Chaque lecture de la liste est tracée côté serveur : elle est chargée une fois, sans rafraîchissement automatique
//! (seul l'accusé la recharge). Le serveur reste juge de la portée : un 403 est affiché comme un refus.

use ent_types::inclusion::{EleveAmenageDto, MesureServieDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleves_amenages_modele::{
    filtrer, libelle_lecture, nb_non_lus, nom_complet, resume_non_lus,
};
use super::suivi_modele::options_motifs_impossible;
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageElevesAmenages() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_mes_eleves_amenages().await });
    view! {
        <Title text="Mes élèves à aménagement"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Mes élèves à aménagement".to_string()
            sous_titre="Les mesures en vigueur pour les élèves de vos classes.".to_string()
        />
        <Alerte
            niveau=Niveau::Info
            titre="Prendre connaissance des mesures d'un élève est enregistré : cela vaut accusé de lecture. Ces informations sont confidentielles."
        />
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos élèves…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun élève à aménagement" message="Aucun élève de vos classes n'a de mesure en vigueur."/>
            }.into_any(),
            Some(Ok(l)) => view! { <Contenu eleves=l liste=liste/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(
    eleves: Vec<EleveAmenageDto>,
    liste: LocalResource<Result<Vec<EleveAmenageDto>, ent_web_api::ApiError>>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let non_lus = RwSignal::new(false);
    let confirmer = RwSignal::new(false);
    let cible = RwSignal::new(None::<(Uuid, String)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let resume = resume_non_lus(nb_non_lus(&eleves));
    let eleves = StoredValue::new(eleves);
    let accuser = Callback::new(move |_| {
        let Some((id, nom)) = cible.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().inclusion_accuser_lecture(id).await?;
            Ok(format!("Lecture enregistrée : mesures de {nom}."))
        });
    });
    view! {
        <section aria-labelledby="inc-el-liste">
            <h2 id="inc-el-liste" class="vs-section-titre">"Élèves"</h2>
            <p class="texte-attenue" aria-live="polite">{resume}</p>
            <RetourEcriture ecriture=ecriture/>
            <div class="inc-filtres">
                <ChampTexte id="inc-el-recherche" libelle="Chercher un élève ou une classe" valeur=texte/>
                <Case id="inc-el-non-lus" libelle="Non lus seulement" coche=non_lus/>
            </div>
            {move || {
                let gardes: Vec<EleveAmenageDto> = eleves.with_value(|l| {
                    filtrer(l, &texte.get(), non_lus.get()).into_iter().cloned().collect()
                });
                if gardes.is_empty() {
                    view! { <EtatVide titre="Aucun résultat" message="Aucun élève ne correspond à ce filtre."/> }.into_any()
                } else {
                    view! {
                        <ul class="jvs-liste">
                            {gardes.into_iter().map(|e| {
                                let nom = nom_complet(&e);
                                let id = e.eleve_id;
                                let nom_cible = nom.clone();
                                let libelle_bouton = if e.lu { "Relire" } else { "Prendre connaissance" };
                                let ton = if e.lu { TonEtat::Ok } else { TonEtat::Avertissement };
                                view! {
                                    <li class="jvs-ligne">
                                        <div>
                                            <strong>{nom.clone()}</strong>
                                            {e.classe.clone().map(|c| format!(" · {c}"))}
                                            " "
                                            <Badge libelle=libelle_lecture(e.lu) ton=ton/>
                                        </div>
                                        <ul class="jvs-liste jvs-liste--discrete" aria-label=format!("Mesures de {nom}")>
                                            {e.mesures.iter().map(|m| view! { <li>{m.libelle.clone()}</li> }).collect_view()}
                                        </ul>
                                        <Application eleve=id mesures=e.mesures.clone() ecriture=ecriture/>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            libelle_accessible=format!("{libelle_bouton} : {nom}")
                                            on_click=Callback::new(move |_| {
                                                cible.set(Some((id, nom_cible.clone())));
                                                confirmer.set(true);
                                            })
                                        >
                                            {libelle_bouton}
                                        </Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <ConfirmationDetaillee
                ouvert=confirmer
                id="inc-el-confirmer"
                titre="Prendre connaissance des mesures ?"
                message=Signal::derive(move || {
                    cible.get().map(|(_, nom)| format!(
                        "Vous allez prendre connaissance des mesures de {nom}. Votre lecture sera enregistrée."
                    )).unwrap_or_default()
                })
                libelle_confirmer="Prendre connaissance"
                on_confirmer=accuser
            />
        </section>
    }
}

/// Noter, mesure par mesure, si elle a été appliquée aujourd'hui (une note par jour, anonyme dans la synthèse).
#[component]
fn Application(eleve: Uuid, mesures: Vec<MesureServieDto>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new("materiel".to_string());
    let noter = move |code: String, statut: &'static str| {
        let motif = (statut == "impossible").then(|| motif.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .inclusion_noter_application(eleve, &code, statut, motif.as_deref())
                .await?;
            Ok("Noté pour aujourd'hui.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Noter l'application d'aujourd'hui"</summary>
            <Selection id=format!("inc-motif-{eleve}") libelle="Motif si impossible" valeur=motif options=options_motifs_impossible()/>
            <ul class="jvs-liste jvs-liste--discrete">
                {mesures.into_iter().map(|m| {
                    let (a, b) = (m.code.clone(), m.code.clone());
                    view! {
                        <li>
                            {m.libelle.clone()} " "
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Appliquée : {}", m.libelle)
                                on_click=Callback::new(move |_| noter(a.clone(), "appliquee"))>"Appliquée"</Bouton>
                            <Bouton variante=Variante::Discret libelle_accessible=format!("Impossible : {}", m.libelle)
                                on_click=Callback::new(move |_| noter(b.clone(), "impossible"))>"Impossible"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </details>
    }
}
