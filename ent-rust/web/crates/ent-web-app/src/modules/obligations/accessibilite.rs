//! Registre public d'accessibilité : un registre par site, rubrique par rubrique, et le PDF à mettre à l'accueil.

use chrono::NaiveDate;
use ent_types::obligations::{
    NouveauRegistreBody, RegistreAccessibiliteDto, RubriqueAccessibiliteBody,
    RubriqueAccessibiliteDto,
};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{date_fr, options, CATEGORIES_ERP, ETATS_RUBRIQUE};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageAccessibilite() -> impl IntoView {
    let moteur = use_droits_moteur();
    let saisir = Memo::new(move |_| moteur.get().a_etablissement("batiment.gerer"));
    let lire = Memo::new(move |_| saisir.get() || moteur.get().a_etablissement("batiment.lire"));
    view! {
        <Title text="Registre d'accessibilité"/>
        <EnTetePage
            surtitre="Bâtiment".to_string()
            titre="Registre public d'accessibilité".to_string()
            sous_titre="Ce que le public doit pouvoir consulter à l'accueil. Imprimez le PDF et joignez-y les pièces citées.".to_string()
        />
        {move || if lire.get() {
            view! { <Registres saisir=saisir.get()/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée aux personnes chargées du bâtiment."/> }.into_any()
        }}
    }
}

#[component]
fn Registres(saisir: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let registres = LocalResource::new(move || {
        version.get();
        async move { session::client().accessibilite_registres().await }
    });
    view! {
        {move || match registres.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registres.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun registre" message="Ouvrez un registre pour chaque site qui accueille du public."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <Registre r=r saisir=saisir version=version/> }).collect_view().into_any(),
        }}
        {saisir.then(|| view! { <Ouvrir version=version/> })}
    }
}

#[component]
fn Ouvrir(version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let site = RwSignal::new(String::new());
    let categorie = RwSignal::new("5".to_string());
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = NouveauRegistreBody {
            site: site.get_untracked(),
            categorie: categorie.get_untracked().parse().unwrap_or(5),
        };
        ecriture.lancer(async move {
            session::client().accessibilite_creer(&b).await?;
            Ok("Registre ouvert.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="ac-ouvrir">
            <h2 id="ac-ouvrir" class="vs-section-titre">"Ouvrir un registre"</h2>
            <form class="pile" on:submit=ouvrir novalidate=true>
                <ChampTexte id="ac-site" libelle="Site" valeur=site/>
                <Selection id="ac-categorie" libelle="Catégorie (voir le dernier avis de la commission de sécurité)" valeur=categorie options=options(&CATEGORIES_ERP)/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ouvrir"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Registre(r: RegistreAccessibiliteDto, saisir: bool, version: RwSignal<u32>) -> impl IntoView {
    let id = r.id;
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let demande = RwSignal::new(false);
    let pdf = LocalResource::new(move || {
        let d = demande.get();
        async move {
            if d {
                Some(session::client().accessibilite_pdf(id).await)
            } else {
                None
            }
        }
    });
    let restant = r
        .rubriques
        .iter()
        .filter(|x| x.statut == "a_completer" || x.a_actualiser)
        .count();
    let titre = format!("{} (catégorie {})", r.site, r.categorie);
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().accessibilite_retirer(id).await?;
            Ok("Registre retiré.".to_string())
        });
    });
    view! {
        <section class="pile carte" aria-label=titre.clone()>
            <h2 class="vs-section-titre">{titre.clone()}</h2>
            {(restant > 0).then(|| view! { <p><Badge libelle=format!("À compléter : {restant}") ton=TonEtat::Avertissement/></p> })}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(true))>"Préparer le PDF d'accueil"</Bouton>
            {move || match pdf.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pdf.refetch())/> }.into_any(),
                Some(Ok(f)) => view! {
                    <p><a class="ui-btn ui-btn--secondaire" href=format!("data:{};base64,{}", f.mime, f.contenu_base64) download=f.nom.clone()>"Télécharger le registre"</a></p>
                }.into_any(),
            }}
            {r.rubriques.into_iter().map(|x| view! { <Rubrique registre=id x=x saisir=saisir version=version/> }).collect_view()}
            {saisir.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=retirer en_cours=ecriture.en_cours>"Retirer ce registre"</Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Rubrique(
    registre: uuid::Uuid,
    x: RubriqueAccessibiliteDto,
    saisir: bool,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let statut = RwSignal::new(x.statut.clone());
    let texte = RwSignal::new(x.texte.clone());
    let date = RwSignal::new(x.date_piece.map(|d| d.to_string()).unwrap_or_default());
    let code = x.code.clone();
    let prefixe = format!("ac-{registre}-{}", x.code);
    let (badge, ton) = match (x.statut.as_str(), x.a_actualiser) {
        (_, true) => ("À renouveler".to_string(), TonEtat::Avertissement),
        ("fourni", _) => ("Fourni".to_string(), TonEtat::Ok),
        ("sans_objet", _) => ("Sans objet".to_string(), TonEtat::Ok),
        _ => ("À compléter".to_string(), TonEtat::Avertissement),
    };
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = RubriqueAccessibiliteBody {
            code: code.clone(),
            statut: statut.get_untracked(),
            texte: texte.get_untracked(),
            date_piece: date.get_untracked().trim().parse::<NaiveDate>().ok(),
        };
        ecriture.lancer(async move {
            session::client().accessibilite_saisir(registre, &b).await?;
            Ok("Enregistré.".to_string())
        });
    };
    view! {
        <details class="pile">
            <summary>{x.libelle.clone()}" "<Badge libelle=badge ton=ton/></summary>
            {if saisir {
                view! {
                    <form class="pile" on:submit=enregistrer novalidate=true>
                        <Selection id=format!("{prefixe}-etat") libelle="État" valeur=statut options=options(&ETATS_RUBRIQUE)/>
                        <ChampTexte id=format!("{prefixe}-texte") libelle="Ce que le public trouve (référence, emplacement, résumé)" valeur=texte/>
                        <ChampTexte id=format!("{prefixe}-date") libelle="Date de la pièce" valeur=date genre="date"/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    </form>
                    <RetourEcriture ecriture=ecriture/>
                }.into_any()
            } else {
                view! { <p>{x.texte.clone()}{x.date_piece.map(|d| format!(" (pièce du {})", date_fr(d)))}</p> }.into_any()
            }}
        </details>
    }
}
