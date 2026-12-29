//! Avenants aux conventions (STG-220 à STG-224) : `/web/stages/avenants[?stage=…]`. La famille demande, l'équipe
//! décide. Avant le départ, la convention se refait ; après le départ, l'avenant se signe sur papier et ne
//! s'applique qu'une fois noté signé.

use ent_types::stages_avenants::*;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_en_phrase};

fn date(s: String) -> Option<chrono::NaiveDate> {
    s.parse().ok()
}

fn etat(e: &str) -> (&'static str, TonEtat) {
    match e {
        "demande" => ("Demandé", TonEtat::Avertissement),
        "a_signer" => ("À signer", TonEtat::Avertissement),
        "applique" => ("Appliqué", TonEtat::Ok),
        "refuse" => ("Refusé", TonEtat::Mal),
        _ => ("Annulé", TonEtat::Neutre),
    }
}

#[component]
pub fn PageAvenants() -> impl IntoView {
    let query = use_query_map();
    let stage = Memo::new(move |_| {
        query
            .with(|q| q.get("stage"))
            .and_then(|s| Uuid::parse_str(&s).ok())
    });
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let s = stage.get();
        async move { session::client().stages_avenants(s).await }
    });
    view! {
        <Title text="Avenants"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Avenants aux conventions".to_string()
            sous_titre="Changer les dates ou le tuteur d'un stage déjà convenu.".to_string()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        {move || stage.get().map(|s| view! { <Demande stage=s ecriture=ecriture/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des avenants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avenant" message="Aucune demande d'avenant. Elle se fait depuis « Mes conventions » ou depuis le dossier de stage."/> }.into_any(),
            Some(Ok(l)) => {
                let decider = moteur.get().a_etablissement("stages.preparer");
                view! {
                    <ul class="stg-liste">
                        {l.into_iter().map(|a| view! { <Avenant a=a decider=decider ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Demande(stage: Uuid, ecriture: Ecriture) -> impl IntoView {
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let demander = move |_| {
        let b = DemanderAvenantBody {
            nouveau_du: date(du.get_untracked()),
            nouveau_au: date(au.get_untracked()),
            nouveau_tuteur_contact_id: None,
            motif: motif.get_untracked(),
        };
        ecriture.lancer_unique(
            "Réponse perdue : vérifiez la liste avant de recommencer.",
            async move {
                session::client().stages_demander_avenant(stage, &b).await?;
                motif.set(String::new());
                Ok("Demande d'avenant envoyée.".to_string())
            },
        );
    };
    view! {
        <div class="stg-carte">
            <h2>"Demander un changement"</h2>
            <p class="texte-attenue">"Pour un changement de tuteur, indiquez son nom dans le motif. Laissez vide une date qui ne change pas ; une fois le stage commencé, seule la date de fin change."</p>
            <ChampTexte id="stg-av-du" libelle="Nouvelle date de début".to_string() valeur=du genre="date"/>
            <ChampTexte id="stg-av-au" libelle="Nouvelle date de fin".to_string() valeur=au genre="date"/>
            <ZoneTexte id="stg-av-motif" libelle="Motif".to_string() valeur=motif/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Envoyer la demande"</Bouton>
        </div>
    }
}

#[component]
fn Avenant(a: AvenantStageDto, decider: bool, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let (libelle, ton) = etat(&a.etat);
    let reponse = RwSignal::new(String::new());
    let signe_le = RwSignal::new(aujourdhui().to_string());
    let decision = move |accepter: bool| {
        let b = DeciderAvenantBody {
            accepter,
            reponse: Some(reponse.get_untracked()).filter(|r| !r.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().stages_decider_avenant(id, &b).await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let signer = move |_| {
        let Some(signe_le) = date(signe_le.get_untracked()) else {
            return;
        };
        let b = SignerAvenantBody { signe_le };
        ecriture.lancer(async move {
            session::client().stages_signer_avenant(id, &b).await?;
            Ok("Avenant appliqué.".to_string())
        });
    };
    let pdf = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().stages_pdf_avenant(id).await?;
            enregistrer_telechargement("avenant.pdf", "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Avenant téléchargé.".to_string())
        });
    };
    let dates = match (a.nouveau_du, a.nouveau_au) {
        (Some(d), Some(f)) => Some(format!(
            "Nouvelles dates : du {} au {}",
            date_en_phrase(d),
            date_en_phrase(f)
        )),
        (Some(d), None) => Some(format!("Nouvelle date de début : {}", date_en_phrase(d))),
        (None, Some(f)) => Some(format!("Nouvelle date de fin : {}", date_en_phrase(f))),
        _ => None,
    };
    let demande = a.etat == "demande";
    let a_signer = a.etat == "a_signer";
    view! {
        <li class="stg-carte">
            <p><strong>{a.eleve}</strong>" · "{a.organisme}" "<Badge libelle=libelle ton=ton/></p>
            {dates.map(|d| view! { <p>{d}</p> })}
            {a.nouveau_tuteur.map(|t| view! { <p>{format!("Nouveau tuteur : {t}")}</p> })}
            <p>{a.motif}</p>
            {a.reponse.map(|r| view! { <p class="texte-attenue">{format!("Réponse : {r}")}</p> })}
            {(decider && demande).then(|| view! {
                <div class="stg-actions">
                    <ChampTexte id=format!("stg-av-r-{id}") libelle="Réponse (obligatoire pour refuser)".to_string() valeur=reponse/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision(true))>"Accepter"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision(false))>"Refuser"</Bouton>
                </div>
            })}
            {(decider && a_signer).then(|| view! {
                <div class="stg-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(pdf)>"Imprimer l'avenant"</Bouton>
                    <ChampTexte id=format!("stg-av-s-{id}") libelle="Signé par toutes les parties le".to_string() valeur=signe_le genre="date"/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer)>"Noter signé et appliquer"</Bouton>
                    <ChampTexte id=format!("stg-av-r-{id}") libelle="Motif de l'abandon".to_string() valeur=reponse/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decision(false))>"Abandonner l'avenant"</Bouton>
                </div>
            })}
        </li>
    }
}
