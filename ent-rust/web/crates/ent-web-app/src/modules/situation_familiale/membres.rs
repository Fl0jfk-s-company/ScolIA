//! Membres des foyers (ADM-20) : ajouter une personne, ou clore son appartenance à la date dite.
//! L'historique reste ; les droits sur l'élève et les comptes payeurs se règlent à part.

use ent_types::dossier_foyers::{AjouterMembreBody, FoyerDto};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// `foyers` : `(identifiant, libellé)` ; `personnes` : les responsables de l'élève.
#[component]
pub fn Membres(
    foyers: Vec<(String, String)>,
    personnes: Vec<(Uuid, String)>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let personnes = StoredValue::new(personnes);
    view! {
        <section class="classe-section" aria-labelledby="sf-membres">
            <h2 id="sf-membres">"Membres des foyers"</h2>
            <p class="texte-attenue">
                "Retirer une personne clôt son appartenance au foyer (résidence, personnes à joindre) : rien n'est effacé de l'historique. Ses droits sur l'élève, les payeurs et les factures ne changent pas et se règlent à part."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {foyers.into_iter().filter_map(|(id, libelle)| id.parse::<Uuid>().ok().map(|id| view! {
                <Foyer foyer=id libelle=libelle personnes=personnes.get_value() ecriture=ecriture/>
            })).collect_view()}
        </section>
    }
}

#[component]
fn Foyer(
    foyer: Uuid,
    libelle: String,
    personnes: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let lu =
        LocalResource::new(move || async move { session::client().fam_lire_foyer(foyer).await });
    let titre = libelle.clone();
    view! {
        <h3>{titre}</h3>
        {move || match lu.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du foyer…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
            }.into_any(),
            Some(Ok(f)) => view! {
                <Contenu f=f libelle=libelle.clone() personnes=personnes.clone() ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn Contenu(
    f: FoyerDto,
    libelle: String,
    personnes: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let foyer = f.id;
    // Dernier jour d'appartenance : vide, le serveur prend la veille.
    let au = RwSignal::new(String::new());
    let confirme = RwSignal::new(None::<Uuid>);
    let ajout = RwSignal::new(String::new());
    let hors: Vec<(String, String)> = personnes
        .into_iter()
        .filter(|(p, _)| !f.membres.iter().any(|m| m.personne_id == *p))
        .map(|(p, n)| (p.to_string(), n))
        .collect();
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(hors.iter().cloned());
    view! {
        <ul class="ui-liste">
            {f.membres.into_iter().map(|m| {
                let personne = m.personne_id;
                let nom = format!("{} {}", m.prenom.clone().unwrap_or_default(), m.nom).trim().to_string();
                let retirer = format!("Retirer {nom} de {libelle}");
                let confirmer = format!("Confirmer le retrait de {nom}");
                view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__principal">{format!("{nom} · depuis le {}", m.du.format("%d/%m/%Y"))}</span>
                        {move || if confirme.get() == Some(personne) {
                            view! {
                                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours libelle_accessible=confirmer.clone()
                                    on_click=Callback::new(move |_| {
                                        let fin = au.get_untracked().parse().ok();
                                        ecriture.lancer(async move {
                                            session::client().fam_retirer_membre(foyer, personne, fin).await?;
                                            Ok("Personne retirée du foyer.".to_string())
                                        });
                                    })>"Confirmer le retrait"</Bouton>
                            }.into_any()
                        } else {
                            view! {
                                <Bouton variante=Variante::Discret libelle_accessible=retirer.clone()
                                    on_click=Callback::new(move |_| confirme.set(Some(personne)))>"Retirer"</Bouton>
                            }.into_any()
                        }}
                    </li>
                }
            }).collect_view()}
        </ul>
        <Show when=move || confirme.get().is_some()>
            <ChampTexte id=format!("sf-membre-au-{foyer}") libelle="Dernier jour dans le foyer (vide : hier)" valeur=au genre="date"/>
        </Show>
        {(!hors.is_empty()).then(|| view! {
            <Selection id=format!("sf-membre-ajout-{foyer}") libelle="Ajouter au foyer" valeur=ajout options=options/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(personne_id) = ajout.get_untracked().parse::<Uuid>() else { return };
                ecriture.lancer(async move {
                    session::client().fam_ajouter_membre(foyer, &AjouterMembreBody { personne_id, du: None }).await?;
                    Ok("Personne ajoutée au foyer.".to_string())
                });
            })>"Ajouter"</Bouton>
        })}
    }
}
