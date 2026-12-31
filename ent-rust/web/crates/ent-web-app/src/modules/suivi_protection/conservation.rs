//! Socle 36, lot SO11 : conservation. `/web/suivi/conservation` : durées en vigueur (propositions à valider par le DPO), échéances à
//! revoir, destruction décidée par une personne (jamais automatique), journal des destructions sans contenu.
//! Le serveur décide du droit (`suivi.conservation.gerer`) ; un refus s'affiche tel quel.

use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    controle_duree, libelle_categorie_conservation, options_categorie_conservation,
};
use super::GardePersonnel;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageConservation() -> impl IntoView {
    view! {
        <Title text="Conservation des données"/>
        <GardePersonnel titre="Conservation des données" sous_titre="Rien n'est détruit seul : vous décidez, échéance par échéance.">
            <ContenuConservation/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuConservation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let durees = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_conservation_durees().await }
    });
    let echeances = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_conservation_echeances().await }
    });
    let journal = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_conservation_journal().await }
    });
    let categorie = RwSignal::new("demande".to_string());
    let mois = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <super::complements::RequisitionsEtFuite ecriture=ecriture version=version/>
        <Alerte niveau=Niveau::Info titre="Durées proposées, à valider">
            <p>"Les durées proposées par défaut doivent être validées par le délégué à la protection des données et un juriste. Vous pouvez les fixer pour votre établissement."</p>
        </Alerte>
        <section aria-labelledby="cons-durees-titre">
            <h2 id="cons-durees-titre">"Durées de conservation"</h2>
            {move || match durees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| durees.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|d| view! {
                        <li>{format!("{} : {} mois", libelle_categorie_conservation(&d.categorie), d.mois)}
                            {d.proposee.then(|| view! { " " <Badge libelle="Valeur proposée" ton=TonEtat::Neutre/> })}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match controle_duree(&mois.get_untracked()) {
                    Ok(m) => {
                        erreur.set(None);
                        let c = categorie.get_untracked();
                        ecriture.lancer(async move { session::client().suivi_conservation_fixer(&c, m).await.map(|()| "Durée enregistrée.".to_string()) });
                    }
                    Err(m) => erreur.set(Some(m)),
                }
            }>
                <Selection id="cons-categorie" libelle="Catégorie" valeur=categorie options=options_categorie_conservation() requis=true/>
                <ChampTexte id="cons-mois" libelle="Durée (mois)" valeur=mois genre="number" requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Fixer la durée"</Bouton>
            </form>
        </section>
        <section aria-labelledby="cons-ech-titre">
            <h2 id="cons-ech-titre">"Échéances à revoir"</h2>
            {move || match echeances.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echeances.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à détruire" message="Aucune donnée n'a atteint son échéance."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|e| {
                        let (c, o) = (e.categorie.clone(), e.objet_id);
                        view! {
                            <li class="jvs-ligne">
                                <h3>{libelle_categorie_conservation(&e.categorie)}</h3>
                                <p>{format!("Échéance : {} · {} élément(s)", date_heure_paris(e.echeance), e.nombre)}</p>
                                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| {
                                    let c = c.clone();
                                    ecriture.lancer(async move {
                                        session::client().suivi_conservation_detruire(&c, o).await
                                            .map(|n| format!("Détruit ({n}). La destruction est inscrite au journal, sans contenu."))
                                    });
                                })>"Détruire (définitif)"</Bouton>
                            </li>
                        }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        <section aria-labelledby="cons-journal-titre">
            <h2 id="cons-journal-titre">"Journal des destructions"</h2>
            {move || match journal.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(_)) => view! { <EtatVide titre="Journal indisponible" message="Vous n'avez pas accès à ce journal."/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune destruction" message="Rien n'a encore été détruit."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|d| view! {
                        <li>{format!("{} : détruit le {}", libelle_categorie_conservation(&d.categorie), date_heure_paris(d.le))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}
