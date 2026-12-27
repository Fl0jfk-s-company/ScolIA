//! Liaisons entre établissements (socle 35, IN9) : `/web/inclusion/liaisons`, pour la gestion. Au départ, la famille
//! donne son accord avant toute transmission ; à l'arrivée, les mesures reçues sont relues. Le serveur juge.

use ent_web_api::inclusion_pilotage::Liaison;
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::pilotage_modele::{libelle_sens, libelle_statut_liaison};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageLiaisons() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().inclusion_liaisons().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Liaisons entre établissements"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Liaisons entre établissements".to_string()
            sous_titre="Transmettre ou recevoir les mesures d'un élève qui change d'établissement.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Nouvelle ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune liaison."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|x| view! { <Une x=x ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Nouvelle(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let correspondant = RwSignal::new(String::new());
    let catalogue = LocalResource::new(|| async { session::client().catalogue_sante().await });
    let codes = RwSignal::new(Vec::<String>::new());
    // Les mesures cochées ne passent jamais d'un élève à l'autre.
    Effect::new(move |_| {
        eleve.track();
        codes.set(Vec::new());
    });
    let saisie = move || -> Option<(Uuid, String)> {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture
                .erreur
                .set(Some("Choisissez un élève.".to_string()));
            return None;
        };
        let c = correspondant.get_untracked().trim().to_string();
        if c.is_empty() {
            ecriture
                .erreur
                .set(Some("Nommez l'autre établissement.".to_string()));
            return None;
        }
        Some((e, c))
    };
    let proposer = move |(): ()| {
        if let Some((e, c)) = saisie() {
            ecriture.lancer(async move {
                session::client().inclusion_liaison_proposer(e, &c).await?;
                Ok("Liaison proposée : la famille doit donner son accord.".to_string())
            });
        }
    };
    let recevoir = move |(): ()| {
        if let Some((e, c)) = saisie() {
            let l = codes.get_untracked();
            if l.is_empty() {
                ecriture
                    .erreur
                    .set(Some("Cochez les mesures reçues.".to_string()));
                return;
            }
            ecriture.lancer(async move {
                session::client()
                    .inclusion_liaison_recevoir(e, &c, &l)
                    .await?;
                Ok("Mesures reçues enregistrées, à relire.".to_string())
            });
        }
    };
    view! {
        <details>
            <summary>"Nouvelle liaison"</summary>
            <ChoixEleve id="inc-li-eleve".to_string() choisi=eleve/>
            <ChampTexte id="inc-li-corr" libelle="Autre établissement" valeur=correspondant requis=true/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(proposer)>"Départ : demander l'accord de la famille"</Bouton>
            <details>
                <summary>"Arrivée : mesures reçues"</summary>
                {move || eleve.with(|_| catalogue.get()).and_then(Result::ok).map(|c| c.amenagements.into_iter().map(|a| {
                    let coche = RwSignal::new(false);
                    let code = a.code.clone();
                    Effect::new(move |_| {
                        let oui = coche.get();
                        codes.update(|l| {
                            l.retain(|x| x != &code);
                            if oui { l.push(code.clone()); }
                        });
                    });
                    view! { <Case id=format!("inc-li-{}", a.code) libelle=a.libelle coche=coche/> }
                }).collect_view())}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(recevoir)>"Enregistrer les mesures reçues"</Bouton>
            </details>
        </details>
    }
}

#[component]
fn Une(x: Liaison, ecriture: Ecriture) -> impl IntoView {
    let id = x.id;
    let mode = RwSignal::new("papier".to_string());
    let geste = move |g: &'static str, fait: &'static str| {
        ecriture.lancer(async move {
            session::client().inclusion_liaison_geste(id, g).await?;
            Ok(fait.to_string())
        });
    };
    let transmettre = move |(): ()| {
        let m = mode.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .inclusion_liaison_transmettre(id, &m)
                .await?;
            Ok("Transmission enregistrée.".to_string())
        });
    };
    let statut = x.statut.clone();
    view! {
        <details>
            <summary>
                <strong>{format!("{} {}", x.prenom, x.nom)}</strong>
                {format!(" : {} {} ", libelle_sens(&x.sens), x.correspondant)}
                <Badge libelle=libelle_statut_liaison(&x.statut) ton=TonEtat::Info/>
            </summary>
            <p>{x.mesures.iter().map(|m| m.replace('_', " ")).collect::<Vec<_>>().join(", ")}</p>
            <ul>
                {x.reponses.iter().map(|r| view! {
                    <li>{format!("{} : {}", if r.partie == "eleve" { "Élève" } else { "Famille" },
                        if r.reponse == "accord" { "accord" } else { "opposition" })}</li>
                }).collect_view()}
            </ul>
            {(statut == "accordee").then(|| view! {
                <Selection id=format!("inc-li-mode-{id}") libelle="Transmis par" valeur=mode
                    options=[("papier", "Courrier"), ("lien", "Lien sécurisé")].map(|(c, l)| (c.to_string(), l.to_string())).to_vec()/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(transmettre)>"Marquer comme transmise"</Bouton>
            })}
            {(statut == "recue").then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste("relecture", "Mesures relues."))>"Marquer comme relues"</Bouton>
            })}
            {matches!(statut.as_str(), "proposee" | "accordee" | "recue").then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste("abandon", "Liaison abandonnée."))>"Abandonner"</Bouton>
            })}
        </details>
    }
}
