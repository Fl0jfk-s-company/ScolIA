//! Remplacement d'un agent sur tous ses services (PRS-48) : aperçu qui n'écrit rien, puis application de ce qui a été
//! prévisualisé. Toute modification des choix invalide l'aperçu (même règle que la montée de classes).

use ent_types::personnels_services::{RemplacementAgentDto, RemplacerAgentBody};
use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::dialogues::Referentiels;
use super::modele::{
    libelle_nature, libelle_resultat, lire_date, phrase_remplacement, remplacement_valide,
    ton_resultat,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn RemplacerAgent(
    refs: LocalResource<Result<Referentiels, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        <section class="srv-section" aria-labelledby="srv-remplacer">
            <h2 id="srv-remplacer" class="vs-section-titre">"Remplacer un agent"</h2>
            <p class="texte-attenue">"Un successeur reprend les interventions d'un agent à partir d'une date (départ, congé long). L'aperçu ne change rien ; un successeur déjà présent n'est jamais écrasé."</p>
            {move || match refs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des agents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| refs.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <FormRemplacement refs=r ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ChoixApercu {
    sortant: String,
    entrant: String,
    a_partir_du: String,
}

#[component]
fn FormRemplacement(refs: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let sortant = RwSignal::new(String::new());
    let entrant = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<(ChoixApercu, RemplacementAgentDto)>);
    let confirmer = RwSignal::new(false);
    let mut options = vec![(String::new(), "Choisir un agent".to_string())];
    options.extend(
        refs.agents
            .iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche.clone())),
    );
    let choix = move || ChoixApercu {
        sortant: sortant.get(),
        entrant: entrant.get(),
        a_partir_du: date.get(),
    };
    let valide = Signal::derive(move || {
        let c = choix();
        remplacement_valide(&c.sortant, &c.entrant, &c.a_partir_du)
    });
    // L'application n'est possible que pour l'aperçu des choix actuels.
    let appliquable = Signal::derive(move || {
        apercu.get().is_some_and(|(c, r)| {
            r.apercu && c == choix() && r.lignes.iter().any(|l| l.resultat == "a_faire")
        })
    });
    let corps = move |apercu_seulement: bool| -> Option<RemplacerAgentBody> {
        let c = ChoixApercu {
            sortant: sortant.get_untracked(),
            entrant: entrant.get_untracked(),
            a_partir_du: date.get_untracked(),
        };
        if !remplacement_valide(&c.sortant, &c.entrant, &c.a_partir_du) {
            return None;
        }
        Some(RemplacerAgentBody {
            agent_sortant_id: Uuid::parse_str(&c.sortant).ok()?,
            agent_entrant_id: Uuid::parse_str(&c.entrant).ok()?,
            a_partir_du: lire_date(&c.a_partir_du)?,
            service_ids: None,
            apercu: apercu_seulement,
        })
    };
    let voir_apercu = Callback::new(move |_| {
        if let Some(b) = corps(true) {
            let c = ChoixApercu {
                sortant: sortant.get_untracked(),
                entrant: entrant.get_untracked(),
                a_partir_du: date.get_untracked(),
            };
            ecriture.lancer(async move {
                let r = session::client().remplacer_agent_services(&b).await?;
                let phrase = phrase_remplacement(&r);
                apercu.set(Some((c, r)));
                Ok(phrase)
            });
        }
    });
    let appliquer = Callback::new(move |_| {
        // Seules les interventions prévisualisées sont reprises.
        let ids: Vec<Uuid> = apercu
            .get_untracked()
            .map(|(_, r)| {
                let mut v: Vec<Uuid> = r
                    .lignes
                    .iter()
                    .filter(|l| l.resultat == "a_faire")
                    .map(|l| l.service_id)
                    .collect();
                v.sort();
                v.dedup();
                v
            })
            .unwrap_or_default();
        if ids.is_empty() {
            ecriture.manque("Sélectionnez au moins une ligne.");
            return;
        }
        if let Some(mut b) = corps(false) {
            b.service_ids = Some(ids);
            ecriture.lancer(async move {
                let r = session::client().remplacer_agent_services(&b).await?;
                let phrase = phrase_remplacement(&r);
                apercu.set(None);
                Ok(phrase)
            });
        }
    });
    let msg = Signal::derive(move || {
        match apercu.get() {
        Some((_, r)) => format!(
            "Reprendre {} intervention(s) à la date choisie ? Les saisies déjà faites gardent leur auteur.",
            r.lignes.iter().filter(|l| l.resultat == "a_faire").count()
        ),
        None => String::new(),
    }
    });
    view! {
        <div class="srv-formulaire">
            <Selection id="srv-rem-sortant" libelle="Agent qui part" valeur=sortant options=options.clone() requis=true/>
            <Selection id="srv-rem-entrant" libelle="Successeur" valeur=entrant options=options requis=true/>
            <ChampTexte id="srv-rem-date" libelle="À partir du" valeur=date genre="date" requis=true/>
        </div>
        <div class="srv-actions">
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !valide.get()) en_cours=ecriture.en_cours on_click=voir_apercu>"Voir l'aperçu"</Bouton>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || !appliquable.get()) on_click=Callback::new(move |_| confirmer.set(true))>"Appliquer le remplacement"</Bouton>
        </div>
        {move || apercu.get().map(|(_, r)| view! { <ApercuRemplacement r=r/> })}
        <ConfirmationDetaillee
            ouvert=confirmer
            id="srv-rem-confirmer"
            titre="Remplacer l'agent"
            message=msg
            libelle_confirmer="Appliquer le remplacement"
            danger=true
            on_confirmer=appliquer
        />
    }
}

#[component]
fn ApercuRemplacement(r: RemplacementAgentDto) -> impl IntoView {
    let titre = if r.apercu {
        "Aperçu du remplacement"
    } else {
        "Remplacement appliqué"
    };
    if r.lignes.is_empty() {
        return view! {
            <EtatVide titre=titre message="Cet agent n'intervient sur aucun service à cette date."/>
        }
        .into_any();
    }
    view! {
        <h3 class="srv-sous-titre">{titre}</h3>
        <ul class="srv-lignes">
            {r.lignes.into_iter().map(|l| view! {
                <li class="srv-ligne">
                    <strong>{libelle_nature(&l.nature)}</strong>
                    <Badge libelle=libelle_resultat(&l.resultat) ton=ton_resultat(&l.resultat)/>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}
