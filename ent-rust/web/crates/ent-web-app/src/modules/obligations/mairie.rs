//! Listes des élèves aux mairies : par commune, à télécharger puis à noter comme envoyées.

use chrono::NaiveDate;
use ent_types::obligations::{CommuneMairieDto, EnvoiMairieBody, ListeMairieDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{csv_commune, date_fr, options, NATURES};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn PageListesMairie() -> impl IntoView {
    let moteur = use_droits_moteur();
    let autorise = Memo::new(move |_| moteur.get().a_etablissement("eleves.exporter"));
    view! {
        <Title text="Listes aux mairies"/>
        <EnTetePage
            surtitre="Élèves".to_string()
            titre="Listes aux mairies".to_string()
            sous_titre="À la rentrée (dans les huit jours), puis les arrivées et départs à la fin de chaque mois, pour les enfants soumis à l'obligation scolaire. L'ENT prépare les listes ; l'envoi reste le vôtre.".to_string()
        />
        {move || if autorise.get() {
            view! { <Preparation/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée aux personnes autorisées à exporter des listes d'élèves."/> }.into_any()
        }}
    }
}

#[component]
fn Preparation() -> impl IntoView {
    let nature = RwSignal::new("rentree".to_string());
    let date = RwSignal::new(String::new());
    let demande = RwSignal::new(None::<(String, NaiveDate)>);
    let erreur = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        let d = demande.get();
        async move {
            match d {
                Some((n, p)) => session::client().mairie_liste(&n, p).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let afficher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match date.get_untracked().trim().parse::<NaiveDate>() {
            Ok(d) => {
                erreur.set(None);
                demande.set(Some((nature.get_untracked(), d)));
            }
            Err(_) => erreur.set(Some("Indiquez une date.".into())),
        }
    };
    view! {
        <section class="pile carte" aria-labelledby="lm-choix">
            <h2 id="lm-choix" class="vs-section-titre">"Préparer une liste"</h2>
            <form class="pile" on:submit=afficher novalidate=true>
                <Selection id="lm-nature" libelle="Liste" valeur=nature options=options(&NATURES)/>
                <ChampTexte id="lm-date" libelle="Arrêtée au (ou un jour du mois voulu)" valeur=date genre="date" erreur=erreur/>
                <Bouton variante=Variante::Primaire soumettre=true>"Préparer"</Bouton>
            </form>
        </section>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Préparation…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(l))) => view! { <Resultat l=l version=version/> }.into_any(),
        }}
    }
}

#[component]
fn Resultat(l: ListeMairieDto, version: RwSignal<u32>) -> impl IntoView {
    let (nature, periode) = (l.nature.clone(), l.periode);
    let echeance = l
        .echeance
        .map(|e| format!("À transmettre au plus tard le {}.", date_fr(e)));
    let manques = [
        ("Sans commune de résidence", l.sans_commune),
        ("Sans date de naissance", l.sans_naissance),
    ];
    let a_part = l.a_traiter_a_part;
    view! {
        <section class="pile carte" aria-labelledby="lm-resultat">
            <h2 id="lm-resultat" class="vs-section-titre">"Par commune"</h2>
            {echeance.map(|e| view! { <p>{e}</p> })}
            {manques.into_iter().filter(|(_, n)| !n.is_empty()).map(|(titre, noms)| view! {
                <p><Badge libelle=format!("{titre} : {}", noms.len()) ton=TonEtat::Avertissement/>" À compléter avant l'envoi."</p>
                // Des centaines de noms à la suite chasseraient les listes hors de l'écran.
                <details open={noms.len() <= 10}>
                    <summary>"Voir les élèves concernés"</summary>
                    <p>{noms.join(", ")}</p>
                </details>
            }).collect_view()}
            {(a_part > 0).then(|| view! {
                <p><Badge libelle=format!("À traiter à part : {a_part}") ton=TonEtat::Avertissement/>
                " Adresses protégées ou dossiers confidentiels : ils ne figurent dans aucune liste. Voyez avec la direction."</p>
            })}
            {if l.communes.is_empty() {
                view! { <EtatVide titre="Aucun enfant à déclarer" message="Rien à envoyer pour cette période."/> }.into_any()
            } else {
                l.communes.into_iter().map(|c| view! { <Commune c=c nature=nature.clone() periode=periode version=version/> }).collect_view().into_any()
            }}
        </section>
    }
}

#[component]
fn Commune(
    c: CommuneMairieDto,
    nature: String,
    periode: NaiveDate,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let date = RwSignal::new(String::new());
    let cog = c.commune_cog.clone();
    let titre = format!("{} : {} enfant(s)", c.commune, c.enfants.len());
    let envoye = c.envoye_le;
    let id_date = format!("lm-envoi-{cog}");
    let fichier = format!("mairie-{cog}-{nature}-{periode}.csv");
    let contenu = StoredValue::new(csv_commune(&c));
    let telecharger = Callback::new(move |_| {
        if let Err(e) =
            enregistrer_telechargement(&fichier, "text/csv", contenu.get_value().as_bytes())
        {
            ecriture.erreur.set(Some(e));
        }
    });
    let noter = move || {
        let Ok(envoye_le) = date.get_untracked().trim().parse() else {
            return ecriture
                .erreur
                .set(Some("Indiquez la date d'envoi.".into()));
        };
        let b = EnvoiMairieBody {
            nature: nature.clone(),
            periode,
            commune_cog: cog.clone(),
            envoye_le,
        };
        ecriture.lancer(async move {
            session::client().mairie_noter_envoi(&b).await?;
            Ok("Envoi noté.".to_string())
        });
    };
    view! {
        <article class="pile" aria-label=titre.clone()>
            <h3>{titre.clone()}</h3>
            {envoye.map(|d| view! { <p><Badge libelle=format!("Envoyée le {}", date_fr(d)) ton=TonEtat::Ok/></p> })}
            <Bouton variante=Variante::Secondaire on_click=telecharger>"Télécharger (CSV)"</Bouton>
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); noter(); } novalidate=true>
                <ChampTexte id=id_date libelle="Date d'envoi à la mairie" valeur=date genre="date"/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter l'envoi"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </article>
    }
}
