//! **« Prépare-moi un message »** (socle 30, lot CH7a) : la personne dit ce que le message doit contenir, l'assistant le rédige, puis la
//! carte de confirmation (`/web/assistant/brouillons/:id`) montre le texte. **Rien n'est envoyé ici** : l'envoi n'a lieu qu'à la
//! confirmation, avec les règles de la messagerie (plage calme, droits du fil).
//!
//! La cible vient de l'adresse : `?fil=<id>` (réponse dans un fil) ou `?eleve=<id>` (premier message à propos d'un élève).

use ent_web_api::ia_types::{PreparerMessageIaBody, TEXTE_IA_MAX};
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Niveau, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use super::modele::consigne_recevable;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

const MENTION: &str = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser.";

#[component]
pub fn PageMessageIa() -> impl IntoView {
    let requete = use_query_map();
    let cible = Memo::new(move |_| {
        requete.with(|q| {
            let fil = q.get("fil").and_then(|v| v.parse::<Uuid>().ok());
            let eleve = q.get("eleve").and_then(|v| v.parse::<Uuid>().ok());
            match (fil, eleve) {
                (Some(f), None) => Some((Some(f), None)),
                (None, Some(e)) => Some((None, Some(e))),
                _ => None,
            }
        })
    });
    view! {
        <Title text="Préparer un message avec l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Préparer un message".to_string()
            sous_titre="Dites ce que le message doit contenir : l'assistant le rédige, vous le relisez et vous décidez de l'envoyer.".to_string()
        />
        {move || match cible.get() {
            None => view! {
                <EtatVide titre="Aucun destinataire choisi"
                    message="Ouvrez une conversation de la messagerie, puis choisissez « Rédiger avec l'assistant »."/>
            }.into_any(),
            Some((fil, eleve)) => view! {
                <super::formation::PorteIa><FormulaireMessage fil=fil eleve=eleve/></super::formation::PorteIa>
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireMessage(fil: Option<Uuid>, eleve: Option<Uuid>) -> impl IntoView {
    let consigne = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let navigate = use_navigate();
    let preparer = move |_| {
        if let Err(m) = consigne_recevable(&consigne.get()) {
            ecriture.erreur.set(Some(m.into()));
            return;
        }
        let b = PreparerMessageIaBody {
            consigne: consigne.get().trim().to_string(),
            fil_id: fil,
            eleve_id: eleve,
        };
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            session::client()
                .ia_preparer_message(&b)
                .await
                .map_err(super::modele::erreur_assistant)
                .map(|r| {
                    navigate(
                        &format!("/web/assistant/brouillons/{}", r.brouillon_id),
                        Default::default(),
                    );
                    "Message préparé : vérifiez-le avant de l'envoyer.".to_string()
                })
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Alerte niveau=Niveau::Info titre=MENTION.to_string()/>
        <section class="classe-section ia-section" aria-labelledby="ia-message">
            <h2 id="ia-message">"Votre consigne"</h2>
            <ZoneTexte id="ia-consigne".to_string() libelle="Que doit dire le message ?".to_string() valeur=consigne requis=true
                aide=format!("{TEXTE_IA_MAX} caractères au plus. L'assistant ne voit aucune donnée de l'ENT : seul ce que vous écrivez ici lui est transmis. N'y mettez ni nom d'élève, ni donnée de santé ; vous les ajouterez en relisant. Le message n'est pas envoyé avant votre confirmation.")/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(preparer)>
                "Rédiger le message"
            </Bouton>
        </section>
    }
}
