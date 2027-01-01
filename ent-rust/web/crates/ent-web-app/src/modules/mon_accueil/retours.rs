//! Signaler un problème, une idée ou un défaut d'accessibilité (P12), et y répondre.

use ent_types::portail_perso::{
    EnvoyerRetour, RetourDto, TraiterRetour, ETATS_RETOUR, NATURES_RETOUR,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, GroupeChoix, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;

use super::modele::{libelle, options};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn ton(etat: &str) -> TonEtat {
    match etat {
        "resolu" => TonEtat::Ok,
        "en_cours" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PageSignaler() -> impl IntoView {
    let requete = use_query_map();
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().retours_miens().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nature = RwSignal::new(
        requete
            .with_untracked(|q| q.get("nature"))
            .filter(|n| NATURES_RETOUR.iter().any(|(c, _)| c == n))
            .unwrap_or_else(|| "probleme".into()),
    );
    let ecran = requete
        .with_untracked(|q| q.get("ecran"))
        .unwrap_or_default();
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecran = StoredValue::new(ecran);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            erreur.set(Some("Décrivez ce qui se passe.".into()));
            return;
        }
        erreur.set(None);
        let b = EnvoyerRetour {
            nature: nature.get_untracked(),
            ecran: ecran.get_value(),
            texte: t,
        };
        ecriture.lancer(async move {
            session::client().retour_envoyer(&b).await?;
            texte.set(String::new());
            Ok("Merci, votre message est transmis à l'établissement.".to_string())
        });
    };
    view! {
        <Title text="Signaler un problème"/>
        <EnTetePage
            surtitre="Aide".to_string()
            titre="Signaler un problème ou proposer une idée".to_string()
            sous_titre="L'établissement lit votre message et vous répond ici.".to_string()
        />
        <Alerte niveau=Niveau::Info titre="N'écrivez aucune donnée personnelle ici.">
            <p>"Pour parler d'un élève ou d'une situation, utilisez la messagerie."</p>
        </Alerte>
        <form class="mac-formulaire" on:submit=envoyer novalidate>
            <GroupeChoix nom="ret-nature" legende="De quoi s'agit-il ?" valeur=nature options=options(&NATURES_RETOUR)/>
            <ZoneTexte id="ret-texte" libelle="Votre message" valeur=texte requis=true erreur=Signal::derive(move || erreur.get())
                aide="Dites ce que vous faisiez et ce que vous attendiez."/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Envoyer"</Bouton>
        </form>
        <section class="mac-section" aria-labelledby="ret-miens">
            <h2 id="ret-miens">"Mes messages"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de vos messages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Vous n'avez encore rien signalé."</p> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| view! { <article class="mac-retour"><Entete retour=r.clone()/><Reponse retour=r/></article> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Entete(retour: RetourDto) -> impl IntoView {
    let detail = [
        Some(retour.cree_le.format("%d/%m/%Y").to_string()),
        retour.auteur,
        Some(format!("Écran : {}", retour.ecran)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    view! {
        <div class="mac-retour__tete">
            <strong>{libelle(&NATURES_RETOUR, &retour.nature)}</strong>
            <Badge libelle=libelle(&ETATS_RETOUR, &retour.etat) ton=ton(&retour.etat)/>
        </div>
        <p class="texte-attenue">{detail}</p>
        <p class="mac-retour__texte">{retour.texte}</p>
    }
}

#[component]
fn Reponse(retour: RetourDto) -> impl IntoView {
    retour.reponse.map(|r| {
        view! { <p class="mac-retour__reponse"><strong>"Réponse : "</strong>{r}</p> }
    })
}

#[component]
pub fn PageRetoursATraiter() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async { session::client().retours_a_traiter().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <Title text="Messages des utilisateurs"/>
        <EnTetePage
            surtitre="Administration".to_string()
            titre="Messages des utilisateurs".to_string()
            sous_titre="Problèmes, idées et défauts d'accessibilité signalés dans l'ENT.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des messages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucun message n'attend de réponse."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| view! { <ATraiter retour=r ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn ATraiter(retour: RetourDto, ecriture: Ecriture) -> impl IntoView {
    let id = retour.id;
    // « Reçu » n'est pas un traitement (le serveur le refuse) : un message neuf se propose « En cours ».
    let etat = RwSignal::new(if retour.etat == "recu" {
        "en_cours".to_string()
    } else {
        retour.etat.clone()
    });
    let reponse = RwSignal::new(retour.reponse.clone().unwrap_or_default());
    view! {
        <article class="mac-retour">
            <Entete retour=retour/>
            <Selection id=format!("ret-etat-{id}") libelle="État" valeur=etat options=options(&ETATS_RETOUR[1..])/>
            <ZoneTexte id=format!("ret-rep-{id}") libelle="Réponse (visible par l'auteur)" valeur=reponse/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let r = reponse.get_untracked().trim().to_string();
                let b = TraiterRetour { etat: etat.get_untracked(), reponse: (!r.is_empty()).then_some(r) };
                ecriture.lancer(async move {
                    session::client().retour_traiter(id, &b).await?;
                    Ok("Réponse enregistrée.".to_string())
                });
            })>"Enregistrer"</Bouton>
        </article>
    }
}
