//! `/web/mes-rappels` : des notes à soi, datées ou non, que personne d'autre ne lit (P11).

use ent_types::portail_perso::{EcrireRappel, RappelPersonnel, RAPPEL_MAX};
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{bascule_fait, libelle_echeance, lire_date};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMesRappels() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().rappels().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let texte = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() || t.chars().count() > RAPPEL_MAX {
            erreur.set(Some(format!("Écrivez entre 1 et {RAPPEL_MAX} caractères.")));
            return;
        }
        let le = match lire_date(&echeance.get_untracked()) {
            Ok(d) => d,
            Err(m) => {
                erreur.set(Some(m.into()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .rappel_creer(&EcrireRappel {
                    texte: t,
                    echeance_le: le,
                    eleve_id: None,
                    fait: false,
                })
                .await?;
            texte.set(String::new());
            echeance.set(String::new());
            Ok("Rappel ajouté.".to_string())
        });
    };
    view! {
        <Title text="Mes rappels"/>
        <EnTetePage
            surtitre="Compte".to_string()
            titre="Mes rappels".to_string()
            sous_titre="Vous seul les lisez. Ils s'effacent à la fin de l'année scolaire.".to_string()
        />
        <form class="mac-formulaire mac-formulaire--ligne" on:submit=ajouter novalidate>
            <ChampTexte id="rap-texte" libelle="À ne pas oublier" valeur=texte requis=true erreur=Signal::derive(move || erreur.get())/>
            <ChampTexte id="rap-date" libelle="Pour le (facultatif)" valeur=echeance genre="date"/>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Ajouter"</Bouton>
        </form>
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de vos rappels…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun rappel" message="Notez ici ce que vous voulez retrouver sur votre accueil."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|r| view! { <Ligne rappel=r ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Ligne(rappel: RappelPersonnel, ecriture: Ecriture) -> impl IntoView {
    let id = rappel.id;
    let detail = [libelle_echeance(&rappel), rappel.eleve.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let (l_fait, l_suppr) = (
        format!("Fait : {}", rappel.texte),
        format!("Supprimer : {}", rappel.texte),
    );
    let (texte, fait) = (rappel.texte.clone(), rappel.fait);
    let suite = StoredValue::new(bascule_fait(&rappel));
    view! {
        <li class="ui-liste__element" class:mac-rappel--fait=fait>
            <input
                type="checkbox"
                class="mac-rappel__case"
                aria-label=l_fait
                prop:checked=fait
                on:change=move |_| {
                    let b = suite.get_value();
                    ecriture.lancer(async move {
                        session::client().rappel_modifier(id, &b).await?;
                        Ok(if b.fait { "Rappel fait." } else { "Rappel à refaire." }.to_string())
                    });
                }
            />
            <span class="mac-rappel__corps">
                <span class="mac-rappel__texte">{texte}</span>
                {(!detail.is_empty()).then(|| view! { <span class="ui-liste__detail">{detail}</span> })}
            </span>
            <Bouton taille=Taille::Compacte variante=Variante::Discret libelle_accessible=l_suppr
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().rappel_supprimer(id).await?;
                    Ok("Rappel supprimé.".to_string())
                }))>"Supprimer"</Bouton>
        </li>
    }
}
