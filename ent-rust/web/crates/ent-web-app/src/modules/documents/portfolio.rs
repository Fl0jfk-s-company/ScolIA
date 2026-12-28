//! Portfolio : l'élève y verse ses travaux, choisit qui les voit et répond aux propositions ; la famille lit ce qui lui
//! est montré.

use ent_web_api::{PortfolioElement, PropositionPortfolio, ResultatRecherche};
use ent_web_ui::{Bouton, ChampTexte, Selection, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::modules::cahier::fichiers::ouvrir_adresse;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn visibilites() -> Vec<(String, String)> {
    [
        ("moi", "Moi seulement"),
        ("mes_professeurs", "Mes professeurs"),
        ("famille", "Ma famille et mes professeurs"),
    ]
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .to_vec()
}

#[component]
pub fn PortfolioEleve(enfant: Option<Uuid>, titre: String) -> impl IntoView {
    let p = LocalResource::new(move || async move { session::client().portfolio(enfant).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| p.refetch()));
    let titre = StoredValue::new(titre);
    view! {
        {move || match p.get() {
            None => ().into_any(),
            Some(Err(e)) if enfant.is_none() => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
            // Un enfant majeur ou une rubrique fermée : rien à montrer à la famille.
            Some(Err(_)) => ().into_any(),
            Some(Ok(p)) if enfant.is_some() && p.elements.is_empty() => ().into_any(),
            Some(Ok(p)) => view! {
                <h2>{titre.get_value()}</h2>
                <RetourEcriture ecriture=ecriture/>
                {p.propositions.into_iter().map(|q| view! { <Proposee q=q ecriture=ecriture/> }).collect_view()}
                {p.elements.is_empty().then(|| view! { <p>"Rien encore. Ajoutez les travaux que vous voulez garder."</p> })}
                <ul class="documents__lignes">
                    {p.elements.into_iter().map(|e| view! { <Travail e=e enfant=enfant ecriture=ecriture/> }).collect_view()}
                </ul>
                {enfant.is_none().then(|| view! { <Ajout ecriture=ecriture/> })}
            }.into_any(),
        }}
    }
}

#[component]
fn Proposee(q: PropositionPortfolio, ecriture: Ecriture) -> impl IntoView {
    let id = q.id;
    let repondre = move |accepter: bool| {
        ecriture.lancer(async move {
            session::client().portfolio_repondre(id, accepter).await?;
            Ok(if accepter {
                "Ajouté à votre portfolio, visible de vous seul.".to_string()
            } else {
                "Proposition déclinée.".to_string()
            })
        });
    };
    view! {
        <p>
            {format!("{} vous propose de garder « {} ».", q.de_nom, q.nom)}
            {q.message.map(|m| format!(" « {m} »"))}" "
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| repondre(true))>"Ajouter"</Bouton>
            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| repondre(false))>"Non merci"</Bouton>
        </p>
    }
}

#[component]
fn Travail(e: PortfolioElement, enfant: Option<Uuid>, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let titre = RwSignal::new(e.titre.clone());
    let matiere = RwSignal::new(e.matiere.clone().unwrap_or_default());
    let reflexion = RwSignal::new(e.reflexion.clone().unwrap_or_default());
    let visibilite = RwSignal::new(e.visibilite.clone());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <li>
            <button type="button" class="documents__lien" on:click=move |_| spawn_local(async move {
                let r = match session::client().portfolio_lien(id, enfant).await {
                    Ok(l) => ouvrir_adresse(&session::client().adresse_signee(&l.url)),
                    Err(e) => Err(message_echec(e)),
                };
                erreur.set(r.err());
            })>{e.titre.clone()}</button>
            <span class="documents__note">{e.matiere.clone()}{e.reflexion.clone().map(|r| format!(" · {r}"))}</span>
            {move || erreur.get().map(|m| view! { <span role="alert" class="documents__note">{m}</span> })}
            {enfant.is_none().then(|| view! {
                <details>
                    <summary>"Modifier"</summary>
                    <ChampTexte id=format!("pf-titre-{id}") libelle="Titre" valeur=titre/>
                    <ChampTexte id=format!("pf-matiere-{id}") libelle="Matière ou projet" valeur=matiere/>
                    <ZoneTexte id=format!("pf-reflexion-{id}") libelle="Ce que j'en retiens" valeur=reflexion/>
                    <Selection id=format!("pf-visibilite-{id}") libelle="Qui le voit" valeur=visibilite options=visibilites()/>
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                        let (t, m, r, v) = (titre.get_untracked(), matiere.get_untracked(), reflexion.get_untracked(), visibilite.get_untracked());
                        ecriture.lancer(async move {
                            session::client().portfolio_modifier(id, &t, &m, &r, &v).await?;
                            Ok("Enregistré.".to_string())
                        })
                    })>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().portfolio_retirer(id).await?;
                        Ok("Retiré du portfolio. Le document d'origine ne bouge pas.".to_string())
                    }))>"Retirer"</Bouton>
                </details>
            })}
        </li>
    }
}

/// Retrouver un de ses travaux par son nom et le verser.
#[component]
fn Ajout(ecriture: Ecriture) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<ResultatRecherche>::new());
    let chercher = move || {
        let q = saisie.get_untracked();
        spawn_local(async move {
            match session::client().espaces_rechercher(q.trim()).await {
                Ok(l) => trouves.set(l.into_iter().filter(|r| !r.dossier).collect()),
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <details>
            <summary>"Ajouter un travail"</summary>
            <p>"Seuls vos travaux, déposés par vous seul ou à plusieurs, peuvent entrer dans votre portfolio."</p>
            <form class="documents__outils" role="search" on:submit=move |ev| { ev.prevent_default(); chercher(); }>
                <ChampTexte id="pf-recherche" libelle="Nom du document" valeur=saisie genre="search"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| chercher())>"Chercher"</Bouton>
            </form>
            <ul class="documents__lignes">
                {move || trouves.get().into_iter().map(|r| {
                    let (element, nom) = (r.id, r.nom.clone());
                    let nom = StoredValue::new(nom);
                    view! {
                        <li>
                            {r.nom.clone()}<span class="documents__note">{r.espace_libelle.clone()}</span>
                            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().portfolio_verser(element, &nom.get_value(), "moi").await?;
                                trouves.set(Vec::new());
                                Ok("Ajouté au portfolio, visible de vous seul.".to_string())
                            }))>"Ajouter"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </details>
    }
}
