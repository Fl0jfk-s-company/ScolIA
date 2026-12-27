//! Socle 36, lot SO7 : cellule de veille et GPDS. `/web/suivi/veille` : tableau des situations (motif codé, actions en retard),
//! inscription d'un élève, clôture codée. Aucun texte libre : aucune donnée clinique. Le serveur réserve l'écran aux membres de la
//! cellule (attestation du DPO exigée) ; un refus s'affiche tel quel.

use ent_web_ui::{
    Alerte, Badge, Bouton, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{libelle_motif_veille, options_motif_veille};
use super::GardePersonnel;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageVeille() -> impl IntoView {
    view! {
        <Title text="Cellule de veille"/>
        <GardePersonnel titre="Cellule de veille" sous_titre="Situations suivies, motifs codés, actions et échéances.">
            <ContenuVeille/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuVeille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let tableau = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_veille_tableau().await }
    });
    let eleve = RwSignal::new(None::<(uuid::Uuid, String)>);
    let motif = RwSignal::new("assiduite".to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="vei-inscrire-titre">
            <h2 id="vei-inscrire-titre">"Inscrire un élève"</h2>
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let Some((id, _)) = eleve.get_untracked() else {
                    erreur.set(Some("Choisissez l'élève.".to_string()));
                    return;
                };
                erreur.set(None);
                let m = motif.get_untracked();
                eleve.set(None);
                ecriture.lancer(async move {
                    session::client().suivi_veille_inscrire(id, &m).await.map(|_| "Élève inscrit.".to_string())
                });
            }>
                {move || match eleve.get() {
                    Some((_, nom)) => view! { <p>{format!("Élève : {nom}")}</p> }.into_any(),
                    None => view! {
                        <RechercheEleve id="vei-eleve" libelle="Élève" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <Selection id="vei-motif" libelle="Motif" valeur=motif options=options_motif_veille() requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Inscrire"</Bouton>
            </form>
        </section>
        <section aria-labelledby="vei-tableau-titre">
            <h2 id="vei-tableau-titre">"Situations suivies"</h2>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune situation" message="La cellule ne suit aucun élève."/> }.into_any(),
                Some(Ok(l)) => {
                    let toutes = l.clone();
                    view! {
                    <ul class="jvs-liste">{l.into_iter().map(|s| {
                        let id = s.id;
                        view! {
                            <li class="jvs-ligne">
                                <p>{format!("{} · {} · depuis le {}", s.eleve_nom, libelle_motif_veille(&s.motif_code), date_heure_paris(s.ouverte_le))}</p>
                                <p>{format!("{} action(s) ouverte(s)", s.actions_ouvertes)}
                                    {(s.actions_en_retard > 0).then(|| view! { " " <Badge libelle=format!("{} en retard", s.actions_en_retard) ton=TonEtat::Avertissement/> })}</p>
                                <Detail situation=id ecriture=ecriture/>
                            </li>
                        }
                    }).collect_view()}</ul>
                    <super::veille_suite::Reunions situations=toutes/>
                }.into_any()
                }
            }}
        </section>
        <super::veille_suite::Agregats/>
    }
}

#[component]
fn Detail(situation: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            {move || if ouvert.get() { "Fermer" } else { "Actions, référent, famille, clôture" }}
        </Bouton>
        {move || ouvert.get().then(|| view! { <super::veille_suite::SuiviSituation situation=situation ecriture=ecriture/> })}
    }
}
