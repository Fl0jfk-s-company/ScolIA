//! `/web/moi/parents` (ADM-38) : l'élève majeur choisit ce que ses parents continuent de voir.
//! Le serveur refuse toute autre personne et ne laisse lever que ses propres fermetures.

use ent_web_api::{ApiError, MonParentDto, ReglageRubrique, ReglerMonParentBody};
use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Bouton, Case, EnTetePage, EtatVide, Niveau, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMesParents() -> impl IntoView {
    let parents = LocalResource::new(|| async { session::client().mes_parents().await });
    let recharger = Callback::new(move |_| parents.refetch());
    view! {
        <Title text="Mes parents"/>
        <EnTetePage titre="Ce que mes parents voient".to_string() sous_titre="À la majorité, c'est à vous de choisir. Les factures restent adressées à la personne qui paie.".to_string()/>
        {move || match parents.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cette page est réservée à l'élève majeur."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun responsable" message="Aucun responsable à régler."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| view! { <CarteParent parent=p recharger=recharger/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn CarteParent(parent: MonParentDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let erreur = RwSignal::new(None::<String>);
    let cases: Vec<(String, String, bool, RwSignal<bool>)> = parent
        .rubriques
        .iter()
        .map(|r| {
            (
                r.code.clone(),
                r.libelle.clone(),
                r.modifiable,
                RwSignal::new(r.ouverte),
            )
        })
        .collect();
    let choix = StoredValue::new(cases.clone());
    let lien = parent.lien_id;
    let enregistrer = Callback::new(move |_| {
        let rubriques = choix.with_value(|v| {
            v.iter()
                .filter(|c| c.2)
                .map(|c| ReglageRubrique {
                    code: c.0.clone(),
                    ouverte: c.3.get_untracked(),
                })
                .collect::<Vec<_>>()
        });
        spawn_local(async move {
            match session::client()
                .regler_mon_parent(lien, &ReglerMonParentBody { rubriques })
                .await
            {
                Ok(_) => {
                    erreur.set(None);
                    notifications.succes("Votre choix est enregistré.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    let id = parent.lien_id;
    view! {
        <section class="pile carte" aria-labelledby=format!("parent-{id}")>
            <h2 id=format!("parent-{id}")>{parent.nom.clone()}</h2>
            {parent.paie.then(|| view! { <p class="texte-attenue">"Cette personne paie des factures : elle continue de les voir."</p> })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <fieldset class="pile">
                <legend class="ui-sr">{format!("Rubriques visibles par {}", parent.nom)}</legend>
                {cases.into_iter().map(|(code, libelle, modifiable, coche)| {
                    let libelle = if modifiable { libelle } else { format!("{libelle} (fermé par l'établissement)") };
                    view! { <Case id=format!("p-{id}-{code}") libelle=libelle coche=coche desactive=!modifiable/> }
                }).collect_view()}
            </fieldset>
            <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
        </section>
    }
}
