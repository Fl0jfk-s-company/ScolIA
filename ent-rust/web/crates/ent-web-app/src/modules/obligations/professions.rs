//! Profession des responsables : la liste à compléter, les incomplets d'abord, et l'export pour le ministère.

use ent_types::obligations::{ListePcsDto, ResponsablePcsDto, SaisiePcsBody, CODES_PCS};
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageProfessions() -> impl IntoView {
    let moteur = use_droits_moteur();
    let autorise = Memo::new(move |_| moteur.get().a_etablissement("personnes.gerer"));
    let exporter = Memo::new(move |_| moteur.get().a_etablissement("eleves.exporter"));
    view! {
        <Title text="Professions des responsables"/>
        <EnTetePage
            surtitre="Responsables".to_string()
            titre="Professions des responsables".to_string()
            sous_titre="La catégorie socioprofessionnelle sert à l'indice de position sociale. Elle est facultative : rien n'est bloqué sans elle.".to_string()
        />
        {move || if autorise.get() {
            view! { <Saisie exporter=exporter.get()/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée aux personnes qui gèrent les responsables."/> }.into_any()
        }}
    }
}

#[component]
fn Saisie(exporter: bool) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let recherche = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        let q = recherche.get();
        async move { session::client().professions(&q).await }
    });
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        recherche.set(texte.get_untracked());
    };
    view! {
        <section class="pile carte" aria-labelledby="pr-liste">
            <h2 id="pr-liste" class="vs-section-titre">"Responsables"</h2>
            <form class="pile" on:submit=chercher novalidate=true>
                <ChampTexte id="pr-recherche" libelle="Nom du responsable ou de l'élève" valeur=texte/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Chercher"</Bouton>
            </form>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Liste l=l version=version/> }.into_any(),
            }}
        </section>
        {exporter.then(|| view! { <Export/> })}
    }
}

#[component]
fn Liste(l: ListePcsDto, version: RwSignal<u32>) -> impl IntoView {
    let bilan = format!("{} renseigné(s) sur {}.", l.renseignes, l.total);
    view! {
        <p>{bilan}</p>
        {if l.responsables.is_empty() {
            view! { <EtatVide titre="Personne à afficher" message="Aucun responsable ne correspond."/> }.into_any()
        } else {
            l.responsables.into_iter().map(|r| view! { <Responsable r=r version=version/> }).collect_view().into_any()
        }}
    }
}

#[component]
fn Responsable(r: ResponsablePcsDto, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let code = RwSignal::new(r.code.map(|c| c.to_string()).unwrap_or_default());
    let profession = RwSignal::new(r.profession.clone().unwrap_or_default());
    let id = r.personne_id;
    let nom = format!("{} {}", r.nom, r.prenom);
    let choix: Vec<(String, String)> =
        std::iter::once((String::new(), "Non renseigné".to_string()))
            .chain(
                CODES_PCS
                    .iter()
                    .map(|(c, l)| (c.to_string(), format!("{c} : {l}"))),
            )
            .collect();
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = SaisiePcsBody {
            personne_id: id,
            code: code.get_untracked().parse().ok(),
            profession: Some(profession.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().profession_saisir(&b).await?;
            Ok("Enregistré.".to_string())
        });
    };
    view! {
        <article class="pile" aria-label=nom.clone()>
            <h3>{nom.clone()}</h3>
            <p>{r.eleves.clone()}</p>
            <form class="pile" on:submit=enregistrer novalidate=true>
                <Selection id=format!("pr-code-{id}") libelle="Catégorie" valeur=code options=choix/>
                <ChampTexte id=format!("pr-metier-{id}") libelle="Profession (facultatif)" valeur=profession/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </article>
    }
}

#[component]
fn Export() -> impl IntoView {
    let demande = RwSignal::new(false);
    let fichier = LocalResource::new(move || {
        let d = demande.get();
        async move {
            if d {
                Some(session::client().professions_export().await)
            } else {
                None
            }
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="pr-export">
            <h2 id="pr-export" class="vs-section-titre">"Exporter"</h2>
            <p>"Une ligne par élève et par responsable. Les dossiers confidentiels n'y sont pas."</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(true))>"Préparer le CSV"</Bouton>
            {move || match fichier.get().flatten() {
                None => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fichier.refetch())/> }.into_any(),
                Some(Ok(f)) => view! {
                    <p><a class="ui-btn ui-btn--secondaire" href=format!("data:{};base64,{}", f.mime, f.contenu_base64) download=f.nom.clone()>"Télécharger le CSV"</a></p>
                }.into_any(),
            }}
        </section>
    }
}
