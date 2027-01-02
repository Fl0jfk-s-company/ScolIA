//! **Articles** (socle 24, F3) : `/web/comptabilite/articles`. Qualification (nature, TVA, unité) avec la
//! proposition du serveur, et création depuis les modèles fournis.

use ent_types::finances_grilles::{ArticleQualifieDto, ModeleArticleDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances_grilles::modele::{libelle_nature, optionnel};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageCatalogue() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Articles"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Articles".to_string()
            sous_titre="Ce que l'établissement facture : nature légale, TVA et unité.".to_string()
        />
        {move || if moteur.get().peut_lire_facturation() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Les articles sont réservés à la comptabilité et à la direction."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let articles = LocalResource::new(|| async { session::client().catalogue_articles().await });
    let modeles = LocalResource::new(|| async { session::client().modeles_articles().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| articles.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section" aria-labelledby="art-liste">
            <h2 id="art-liste">"Articles de l'établissement"</h2>
            {move || match articles.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| articles.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun article" message="Créez le premier depuis un modèle."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">{l.into_iter().map(|a| view! { <Article a=a ecriture=ecriture/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
        {move || modeles.get().and_then(Result::ok).map(|m| view! { <DepuisModele modeles=m ecriture=ecriture/> })}
    }
}

#[component]
fn Article(a: ArticleQualifieDto, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let nature = a
        .nature_legale
        .as_deref()
        .map(libelle_nature)
        .unwrap_or("nature à préciser");
    let proposition = (!a.qualifie || a.a_valider)
        .then(|| a.proposition.clone())
        .flatten();
    view! {
        <li class="ui-liste__ligne">
            <span><strong>{format!("{} — {}", a.code, a.libelle)}</strong>{format!(" · {nature}")}</span>
            {(!a.qualifie).then(|| view! { <Badge libelle="À qualifier" ton=TonEtat::Avertissement/> })}
            {proposition.map(|p| {
                let explication = p.explication.clone();
                view! {
                    <span class="texte-attenue">{explication}</span>
                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Valider la proposition pour {}", a.libelle)
                        on_click=Callback::new(move |_| {
                            let p = p.clone();
                            ecriture.lancer(async move {
                                session::client().qualifier_article(id, &p).await?;
                                Ok("Article qualifié.".to_string())
                            });
                        })>"Valider la proposition"</Bouton>
                }
            })}
        </li>
    }
}

#[component]
fn DepuisModele(modeles: Vec<ModeleArticleDto>, ecriture: Ecriture) -> impl IntoView {
    let choix = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(modeles.iter().map(|m| (m.code.clone(), m.libelle.clone())))
        .collect();
    let remarques = StoredValue::new(modeles);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = choix.get_untracked();
        if m.is_empty() {
            return ecriture.erreur.set(Some("Choisissez un modèle.".into()));
        }
        let (c, l, p) = (
            optionnel(&code.get_untracked()),
            optionnel(&libelle.get_untracked()),
            optionnel(&compte.get_untracked()),
        );
        ecriture.lancer(async move {
            session::client()
                .creer_article_depuis_modele(&m, c.as_deref(), l.as_deref(), p.as_deref())
                .await?;
            Ok("Article créé.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="art-modele">
            <h2 id="art-modele">"Créer depuis un modèle"</h2>
            <form class="ui-formulaire" on:submit=creer novalidate=true>
                <Selection id="art-choix" libelle="Modèle" valeur=choix options=options/>
                {move || remarques.with_value(|m| m.iter().find(|x| x.code == choix.get()).and_then(|x| x.remarque.clone()))
                    .map(|r| view! { <p class="texte-attenue">{r}</p> })}
                <ChampTexte id="art-code" libelle="Code (facultatif)" valeur=code/>
                <ChampTexte id="art-libelle" libelle="Libellé (facultatif)" valeur=libelle/>
                <ChampTexte id="art-compte" libelle="Compte de produit (facultatif)" valeur=compte/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer l'article"</Bouton>
            </form>
        </section>
    }
}
