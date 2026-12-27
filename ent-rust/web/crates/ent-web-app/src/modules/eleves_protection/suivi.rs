//! Suivi de l'établissement : élèves protégés, photos à valider, photos manquantes.

use ent_web_ui::{AccesRefuse, EnTetePage, LienBouton, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::jour;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

/// Nombre d'élèves nommés au plus dans la liste des photos manquantes.
const MANQUANTES_AFFICHEES: usize = 50;

#[component]
fn LienEleve(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().eleve_fiche(eleve).await });
    let nom = move || match fiche.get() {
        Some(Ok(f)) => format!("{} {} {}", f.prenom, f.nom, f.classe.unwrap_or_default()),
        _ => "Élève".to_string(),
    };
    view! { <a href=format!("{}/{eleve}/protection", navigation::ELEVES)>{nom}</a> }
}

#[component]
pub fn PageSuiviProtection() -> impl IntoView {
    let moteur = use_droits_moteur();
    let confidentiel = Signal::derive(move || moteur.get().a("eleves.confidentiel.gerer"));
    let photo = Signal::derive(move || moteur.get().a("eleves.photo.gerer"));
    view! {
        <Title text="Élèves protégés et photos"/>
        <EnTetePage
            surtitre="Établissement".to_string()
            titre="Élèves protégés et photos".to_string()
            sous_titre="Ouvrez un élève pour agir.".to_string()
        >
            <LienBouton href=navigation::ELEVES variante=Variante::Secondaire>"Liste des élèves"</LienBouton>
        </EnTetePage>
        {move || (!confidentiel.get() && !photo.get()).then(|| view! { <AccesRefuse/> })}
        {move || confidentiel.get().then(|| view! { <Proteges/> })}
        {move || photo.get().then(|| view! { <APhotographier/> })}
    }
}

#[component]
fn Proteges() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().eleves_proteges().await });
    view! {
        <section class="classe-section" aria-labelledby="sp-proteges">
            <h2 id="sp-proteges">"Élèves protégés"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun élève protégé."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|m| view! {
                            <li class="ui-liste__element">
                                <LienEleve eleve=m.eleve_id/>
                                <span class="texte-attenue">{format!("depuis le {}", jour(m.du))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn APhotographier() -> impl IntoView {
    let a_valider = LocalResource::new(|| async { session::client().photos_a_valider().await });
    let manquantes = LocalResource::new(|| async { session::client().photos_manquantes().await });
    view! {
        <section class="classe-section" aria-labelledby="sp-valider">
            <h2 id="sp-valider">"Photos à valider"</h2>
            {move || match a_valider.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_valider.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune photo en attente."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="ui-liste__element"><LienEleve eleve=p.eleve_id/></li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="classe-section" aria-labelledby="sp-manquantes">
            <h2 id="sp-manquantes">"Photos manquantes"</h2>
            {move || match manquantes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| manquantes.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.eleves.is_empty() => view! { <p>"Aucune photo ne manque."</p> }.into_any(),
                Some(Ok(l)) => {
                    let total = l.eleves.len();
                    view! {
                        <p>{format!("{total} élève(s) sans photo ni refus.")}</p>
                        <ul class="ui-liste">
                            {l.eleves.into_iter().take(MANQUANTES_AFFICHEES).map(|id| view! {
                                <li class="ui-liste__element"><LienEleve eleve=id/></li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}
