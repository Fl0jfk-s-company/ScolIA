//! Catalogue d'achat (CG3b) : `/web/comptabilite/catalogue-achats`. Les articles que les demandes d'achat pré-remplissent
//! (désignation, prix, TVA, fournisseur habituel). Lecture : `achats.demander`, `achats.valider` ou `achats.commander` ;
//! création et modification : `achats.commander`. Le serveur décide ; l'écran relaie.

use ent_types::comptabilite_achats::{ArticleCatalogueDto, ModifierArticleBody};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_CATALOGUE_ACHATS: &str = "/web/comptabilite/catalogue-achats";

#[component]
pub fn PageCatalogueAchats() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Catalogue d'achat"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Catalogue d'achat".to_string()
            sous_titre="Les articles que les demandes d'achat pré-remplissent : prix, TVA et fournisseur habituel.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !(moteur.get().a("achats.demander") || moteur.get().a("achats.valider") || moteur.get().a("achats.commander")) => {
                view! { <AccesRefuse message="Cette page est réservée aux achats."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite/achats">"← Achats"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let catalogue = LocalResource::new(|| async { session::client().cg_catalogue_achat().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| catalogue.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="cat-liste">
            <h2 id="cat-liste" class="vs-section-titre">"Articles"</h2>
            {move || match catalogue.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| catalogue.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Catalogue vide" message="Ajoutez les achats courants (papier, produits d'entretien, abonnements) pour accélérer les demandes."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|a| view! { <LigneArticle a=a ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || moteur.get().a("achats.commander").then(|| view! { <NouvelArticle ecriture=ecriture/> })}
    }
}

#[component]
fn LigneArticle(a: ArticleCatalogueDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id: Uuid = a.id;
    let actif = a.actif;
    let nouveau_prix = RwSignal::new(String::new());
    let code_article = a.code.clone();
    view! {
        <li class="voy-ligne">
            <Badge libelle=if actif { "Actif" } else { "Désactivé" } ton=if actif { TonEtat::Ok } else { TonEtat::Neutre }/>
            " "{phrase_article(&a)}
            {move || moteur.get().a("achats.commander").then(|| view! {
                " "
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    libelle_accessible=format!("{} l'article {}", if actif { "Désactiver" } else { "Réactiver" }, a.code)
                    on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client()
                                .cg_modifier_article(id, &ModifierArticleBody { actif: Some(!actif), ..Default::default() })
                                .await?;
                            Ok(if actif { "Article désactivé : il n'est plus proposé aux demandes." } else { "Article réactivé." }.to_string())
                        });
                    })>{if actif { "Désactiver" } else { "Réactiver" }}</Bouton>
                <details>
                    <summary>{format!("Changer le prix de {code_article}")}</summary>
                    <ChampTexte id=format!("cat-prix-{id}") libelle="Nouveau prix unitaire (€ HT)" valeur=nouveau_prix inputmode="decimal"/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        match prix_ht_depuis_saisie(&nouveau_prix.get_untracked()) {
                            Err(m) => ecriture.erreur.set(Some(m)),
                            Ok(p) => ecriture.lancer(async move {
                                session::client()
                                    .cg_modifier_article(id, &ModifierArticleBody { prix_unitaire_ht_centimes: Some(p), ..Default::default() })
                                    .await?;
                                Ok("Prix modifié : les prochaines demandes l'utilisent.".to_string())
                            }),
                        }
                    })>"Enregistrer le prix"</Bouton>
                </details>
            })}
        </li>
    }
}

#[component]
fn NouvelArticle(ecriture: Ecriture) -> impl IntoView {
    let categories = LocalResource::new(|| async { session::client().cg_categories_achat().await });
    let fournisseurs = LocalResource::new(|| async {
        session::client().cg_fournisseurs(Some("actif"), None).await
    });
    let code = RwSignal::new(String::new());
    let designation = RwSignal::new(String::new());
    let unite = RwSignal::new(String::new());
    let prix = RwSignal::new(String::new());
    let tva = RwSignal::new(String::new());
    let categorie = RwSignal::new(String::new());
    let fournisseur = RwSignal::new(String::new());
    let envoyer = move || match composer_article(
        &code.get_untracked(),
        &designation.get_untracked(),
        &unite.get_untracked(),
        &prix.get_untracked(),
        &tva.get_untracked(),
        &categorie.get_untracked(),
        &fournisseur.get_untracked(),
    ) {
        Err(m) => ecriture.erreur.set(Some(m)),
        Ok(b) => ecriture.lancer(async move {
            let a = session::client().cg_creer_article(&b).await?;
            Ok(format!("Article {} ajouté au catalogue.", a.code))
        }),
    };
    view! {
        <section aria-labelledby="cat-nouveau">
            <h2 id="cat-nouveau" class="vs-section-titre">"Nouvel article"</h2>
            <form on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <ChampTexte id="cat-code" libelle="Code (majuscules, chiffres, - ou _)" valeur=code requis=true/>
                <ChampTexte id="cat-designation" libelle="Désignation" valeur=designation requis=true/>
                <ChampTexte id="cat-unite" libelle="Unité (facultatif, ex. boîte)" valeur=unite/>
                <ChampTexte id="cat-prix" libelle="Prix unitaire (€ HT)" valeur=prix inputmode="decimal" requis=true/>
                <ChampTexte id="cat-tva" libelle="TVA en % (facultatif)" valeur=tva inputmode="decimal"/>
                {move || categories.get().and_then(Result::ok).map(|l| {
                    let mut options = vec![(String::new(), "Aucune".to_string())];
                    options.extend(l.iter().filter(|c| c.actif).map(|c| (c.code.clone(), format!("{} · {}", c.compte_numero, c.libelle))));
                    view! { <Selection id="cat-categorie" libelle="Catégorie d'achat" valeur=categorie options=options/> }
                })}
                {move || fournisseurs.get().and_then(Result::ok).map(|l| {
                    let mut options = vec![(String::new(), "Aucun".to_string())];
                    options.extend(l.iter().map(|f| (f.id.to_string(), format!("{} · {}", f.numero, f.raison_sociale))));
                    view! { <Selection id="cat-fournisseur" libelle="Fournisseur habituel" valeur=fournisseur options=options/> }
                })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter au catalogue"</Bouton>
            </form>
        </section>
    }
}
