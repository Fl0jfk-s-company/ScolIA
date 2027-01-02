//! Supervision motivée d'une conversation (`/web/messages/supervision?fil=…`) : motif écrit, lecture journalisée pendant
//! 24 heures, retrait d'un message, export d'une conversation gelée. Le serveur refuse tout compte non habilité.

use ent_web_api::{FilSupervise, MessageSupervise};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Dialogue, EnTetePage, Niveau, Selection, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::modele::{en_local, libelle_date_heure};
use super::moderation_modele::{motif_ecrit, options, MOTIFS_GEL, MOTIFS_RETRAIT};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::aujourdhui;

pub fn adresse_supervision(fil: Uuid) -> String {
    format!("/web/messages/supervision?fil={fil}")
}

#[component]
pub fn PageSupervision() -> impl IntoView {
    let query = use_query_map();
    let fil =
        Memo::new(move |_| query.with(|q| q.get("fil").and_then(|v| Uuid::parse_str(&v).ok())));
    let motif = RwSignal::new(String::new());
    let contenu = RwSignal::new(None::<(Uuid, FilSupervise)>);
    let relire = Callback::new(move |_: ()| {
        if let Some((id, _)) = contenu.get_untracked() {
            leptos::task::spawn_local(async move {
                match session::client().msgp_lire_supervision(id).await {
                    Ok(f) => contenu.set(Some((id, f))),
                    Err(_) => contenu.set(None),
                }
            });
        }
    });
    let ecriture = Ecriture::nouveau(relire);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fil.get_untracked() else {
            return;
        };
        match motif_ecrit(&motif.get_untracked()) {
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
            Ok(m) => ecriture.lancer(async move {
                let client = session::client();
                let ouverte = client.msgp_ouvrir_supervision(f, &m).await?;
                let lu = client.msgp_lire_supervision(ouverte.id).await?;
                contenu.set(Some((ouverte.id, lu)));
                Ok("Consultation ouverte pour 24 heures, journalisée.".to_string())
            }),
        }
    };
    view! {
        <Title text="Supervision d'une conversation"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Consultation motivée".to_string()
            sous_titre="Correspondance privée : chaque accès est motivé, limité à 24 heures et journalisé.".to_string()
        />
        {move || fil.get().is_none().then(|| view! { <Alerte niveau=Niveau::Erreur titre="Aucune conversation désignée."/> })}
        {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        <form on:submit=ouvrir novalidate>
            <ZoneTexte id="supervision-motif" libelle="Motif de la consultation" valeur=motif desactive=occupe/>
            <Bouton soumettre=true en_cours=occupe>"Consulter la conversation"</Bouton>
        </form>
        <ExporterFil fil=fil/>
        {move || contenu.get().map(|(_, f)| view! {
            <section aria-labelledby="supervision-fil">
                <h2 id="supervision-fil">{f.sujet}</h2>
                <ul class="msg-suivi-liste">
                    {f.messages.into_iter().map(|m| view! { <LigneSupervisee m=m ecriture=ecriture/> }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn LigneSupervisee(m: MessageSupervise, ecriture: Ecriture) -> impl IntoView {
    let droits = use_droits();
    let retrait = RwSignal::new(false);
    let motif = RwSignal::new(MOTIFS_RETRAIT[0].0.to_string());
    let id = m.id;
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let retirer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().msgp_retirer_message(id, &code).await?;
            retrait.set(false);
            Ok("Message retiré ; son contenu reste conservé.".to_string())
        });
    };
    let date = en_local(&m.envoye_le.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default();
    let retire = m.retire_par.is_some();
    let libelle_retrait = m.retire_par.as_deref().map(|r| {
        if r == "auteur" {
            "Retiré par son auteur"
        } else {
            "Retiré par l'établissement"
        }
    });
    let pieces =
        (m.pieces > 0).then(|| format!("{} pièce(s) jointe(s), non affichée(s) ici", m.pieces));
    view! {
        <li class="carte">
            <p><strong>{m.auteur}</strong>" · "{date}</p>
            {libelle_retrait.map(|l| view! { <p><em>{l}</em></p> })}
            <p class="msg__corps">{m.corps}</p>
            {pieces.map(|p| view! { <p>{p}</p> })}
            <Show when=move || droits.get().direction && !retire>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| retrait.set(true))>"Retirer ce message"</Bouton>
            </Show>
            <Dialogue ouvert=retrait titre="Retirer ce message" id=format!("retrait-{id}")>
                <form on:submit=retirer novalidate>
                    <p>"Les participants ne le verront plus ; le contenu reste conservé comme preuve."</p>
                    <Selection id=format!("retrait-motif-{id}") libelle="Motif" valeur=motif options=options(&MOTIFS_RETRAIT)/>
                    <div class="ui-dialogue__actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| retrait.set(false))>"Annuler"</Bouton>
                        <Bouton soumettre=true en_cours=occupe>"Retirer"</Bouton>
                    </div>
                </form>
            </Dialogue>
        </li>
    }
}

#[component]
fn ExporterFil(fil: Memo<Option<Uuid>>) -> impl IntoView {
    let droits = use_droits();
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let exporter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fil.get_untracked() else {
            return;
        };
        let m = match motif_ecrit(&motif.get_untracked()) {
            Ok(m) => m,
            Err(m) => return erreur.set(Some(m.to_string())),
        };
        let r = reference.get_untracked().trim().to_string();
        erreur.set(None);
        en_cours.set(true);
        leptos::task::spawn_local(async move {
            match session::client().msgp_exporter(f, &m, &r).await {
                Ok(octets) => {
                    let (nom, mime) = if octets.starts_with(b"PK") {
                        ("conversation.zip", "application/zip")
                    } else {
                        ("conversation.pdf", "application/pdf")
                    };
                    if let Err(e) = enregistrer_telechargement(nom, mime, &octets) {
                        erreur.set(Some(e));
                    }
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    let motif_gel = RwSignal::new(MOTIFS_GEL[0].0.to_string());
    let gel = RwSignal::new(None::<String>);
    let geler = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(f) = fil.get_untracked() else {
            return;
        };
        let m = motif_gel.get_untracked();
        erreur.set(None);
        gel.set(None);
        leptos::task::spawn_local(async move {
            match session::client().geler_conversation(f, &m).await {
                Ok(pose) => gel.set(Some(
                    if pose {
                        "Conversation gelée : rien n'en sera effacé ni modifié."
                    } else {
                        "Cette conversation était déjà gelée."
                    }
                    .to_string(),
                )),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <Show when=move || droits.get().direction>
            <details>
                <summary>"Exporter pour une plainte ou une réquisition"</summary>
                <p>"La conversation doit être gelée. Le document porte l'empreinte de chaque message ; l'export est journalisé."</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || gel.get().map(|m| view! { <p role="status">{m}</p> })}
                <form on:submit=geler novalidate>
                    <Selection id="gel-motif" libelle="Motif du gel" valeur=motif_gel options=options(&MOTIFS_GEL)/>
                    <Bouton soumettre=true variante=Variante::Secondaire>"Geler la conversation"</Bouton>
                </form>
                <form on:submit=exporter novalidate>
                    <ChampTexte id="export-motif" libelle="Motif" valeur=motif/>
                    <ChampTexte id="export-reference" libelle="Référence (plainte, réquisition)" valeur=reference/>
                    <Bouton soumettre=true en_cours=Signal::derive(move || en_cours.get())>"Produire le PDF"</Bouton>
                </form>
            </details>
        </Show>
    }
}
