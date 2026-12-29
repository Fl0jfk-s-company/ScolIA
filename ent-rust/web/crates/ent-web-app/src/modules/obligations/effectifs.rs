//! Constat d'effectifs figé : ce que l'on présente à chaque commune pour justifier les forfaits.

use chrono::NaiveDate;
use ent_types::obligations::{CommuneConstatDto, ConstatDto, EleveConstatDto, NouveauConstatBody};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{csv_constat, date_fr};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn PageConstatEffectifs() -> impl IntoView {
    let moteur = use_droits_moteur();
    let autorise = Memo::new(move |_| moteur.get().a_etablissement("eleves.exporter"));
    view! {
        <Title text="Constat d'effectifs"/>
        <EnTetePage
            surtitre="Élèves".to_string()
            titre="Constat d'effectifs par commune".to_string()
            sous_titre="Figé à une date : il ne change plus, même si les dossiers évoluent. Le montant du forfait n'est pas calculé ici.".to_string()
        />
        {move || if autorise.get() {
            view! { <Constats/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée aux personnes autorisées à exporter des listes d'élèves."/> }.into_any()
        }}
    }
}

#[component]
fn Constats() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let date = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<uuid::Uuid>);
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().constats_effectifs().await }
    });
    let detail = LocalResource::new(move || {
        let id = choisi.get();
        async move {
            match id {
                Some(id) => session::client().constat_effectifs(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let figer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(arrete_au) = date.get_untracked().trim().parse::<NaiveDate>() else {
            return ecriture.erreur.set(Some("Indiquez une date.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .constat_figer(&NouveauConstatBody { arrete_au })
                .await?;
            Ok("Constat figé.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="ef-figer">
            <h2 id="ef-figer" class="vs-section-titre">"Figer un constat"</h2>
            <form class="pile" on:submit=figer novalidate=true>
                <ChampTexte id="ef-date" libelle="Arrêté au" valeur=date genre="date"/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Figer"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun constat" message="Figez le premier à la date demandée par la commune."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| {
                    let libelle = format!("Au {} : {} élève(s)", date_fr(c.arrete_au), c.effectif);
                    view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(c.id)))>{libelle}</Bouton> }
                }).collect_view().into_any(),
            }}
        </section>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(c))) => view! { <Detail c=c/> }.into_any(),
        }}
    }
}

fn noms(l: &[EleveConstatDto]) -> String {
    l.iter()
        .map(|e| format!("{} {}", e.nom, e.prenom))
        .collect::<Vec<_>>()
        .join(", ")
}

#[component]
fn Detail(c: ConstatDto) -> impl IntoView {
    let titre = format!("Constat au {}", date_fr(c.resume.arrete_au));
    let jour = c.resume.arrete_au;
    let manques = [
        (
            "En alternance sur deux communes, à répartir",
            noms(&c.alternance),
            c.alternance.len(),
        ),
        (
            "Sans commune de résidence",
            noms(&c.sans_commune),
            c.sans_commune.len(),
        ),
    ];
    let a_part = c.a_traiter_a_part;
    view! {
        <section class="pile carte" aria-label=titre.clone()>
            <h2 class="vs-section-titre">{titre.clone()}</h2>
            {manques.into_iter().filter(|m| m.2 > 0).map(|(t, qui, n)| view! {
                <p><Badge libelle=format!("{t} : {n}") ton=TonEtat::Avertissement/>" "{qui}</p>
            }).collect_view()}
            {(a_part > 0).then(|| view! {
                <p><Badge libelle=format!("À traiter à part : {a_part}") ton=TonEtat::Avertissement/>
                " Adresses protégées ou dossiers confidentiels : comptés, jamais nommés."</p>
            })}
            {c.communes.into_iter().map(|x| view! { <Commune c=x jour=jour/> }).collect_view()}
        </section>
    }
}

#[component]
fn Commune(c: CommuneConstatDto, jour: NaiveDate) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let titre = format!("{} : {} élève(s)", c.commune, c.eleves.len());
    let par_niveau = c
        .niveaux
        .iter()
        .map(|(n, k)| format!("{n} : {k}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let fichier = format!("constat-{}-{jour}.csv", c.commune_cog);
    let contenu = StoredValue::new(csv_constat(&c));
    let telecharger = Callback::new(move |_| {
        erreur.set(
            enregistrer_telechargement(&fichier, "text/csv", contenu.get_value().as_bytes()).err(),
        );
    });
    view! {
        <article class="pile" aria-label=titre.clone()>
            <h3>{titre.clone()}</h3>
            <p>{par_niveau}</p>
            <Bouton variante=Variante::Secondaire on_click=telecharger>"Télécharger la liste (CSV)"</Bouton>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
        </article>
    }
}
