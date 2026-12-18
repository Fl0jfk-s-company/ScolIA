//! Ajout à la main d'une ligne à un état non arrêté (socle 49, RH24) : la personne se choisit par son nom, puis son engagement
//! par sa nature et ses dates ; la nature de la ligne vient d'une liste fermée non médicale. Aucun identifiant affiché.

use chrono::NaiveDate;
use ent_types::paie_rh::EngagementAgentDto;
use ent_types::personnels::AgentResumeDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{composer_ligne, libelle_nature_ligne, NATURES_LIGNE};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_engagement(g: &EngagementAgentDto) -> String {
    let nature = g.nature_engagement.replace('_', " ");
    format!("{nature} depuis le {}", g.du.format("%d/%m/%Y"))
}

#[component]
pub fn AjouterLigne(etat: Uuid, mois: NaiveDate, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Ajouter une ligne"</Bouton>
        {move || ouvert.get().then(|| view! { <Formulaire etat=etat mois=mois ecriture=ecriture ouvert=ouvert/> })}
    }
}

#[component]
fn Formulaire(
    etat: Uuid,
    mois: NaiveDate,
    ecriture: Ecriture,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    let annuaire = LocalResource::new(|| async {
        let mut a = session::client().absp_annuaire().await?;
        a.retain(|x| x.etat == "actif");
        a.sort_by(|x, y| x.nom_affiche.cmp(&y.nom_affiche));
        Ok::<Vec<AgentResumeDto>, ApiError>(a)
    });
    let agent = RwSignal::new(String::new());
    let engagement = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    Effect::new(move |_| {
        let _ = agent.get();
        engagement.set(String::new());
    });
    let engagements = LocalResource::new(move || {
        let a = agent.get();
        async move {
            match Uuid::parse_str(&a) {
                Ok(id) => session::client().rh_engagements_agent(id, mois).await,
                Err(_) => Ok(Vec::<EngagementAgentDto>::new()),
            }
        }
    });
    let mut options_nature = vec![(String::new(), "Choisir…".to_string())];
    options_nature.extend(
        NATURES_LIGNE
            .iter()
            .map(|c| (c.to_string(), libelle_nature_ligne(c).to_string())),
    );
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_ligne(
            &engagement.get_untracked(),
            &nature.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &heures.get_untracked(),
            mois,
        );
        ecriture.lancer(async move {
            let (e, n, d, f, h) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_saisir_ligne_etat(etat, e, &n, d, f, h)
                .await?;
            ouvert.set(false);
            Ok("Ligne ajoutée à l'état.".to_string())
        });
    };
    view! {
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de l'annuaire…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(a.into_iter().map(|x| (x.agent_id.to_string(), x.nom_affiche)));
                let options_nature = options_nature.clone();
                view! {
                    <form class="rhe-actions" on:submit=envoyer novalidate=true>
                        <Selection id=format!("al-agent-{etat}") libelle="Personne" valeur=agent options=options requis=true/>
                        {move || match engagements.get() {
                            None => view! { <Squelette lignes=1 libelle="Chargement des engagements…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| engagements.refetch())/> }.into_any(),
                            Some(Ok(l)) => {
                                let mut o = vec![(String::new(), "Choisir…".to_string())];
                                o.extend(l.iter().map(|g| (g.engagement_id.to_string(), libelle_engagement(g))));
                                view! { <Selection id=format!("al-eng-{etat}") libelle="Engagement" valeur=engagement options=o requis=true/> }.into_any()
                            }
                        }}
                        <Selection id=format!("al-nature-{etat}") libelle="Nature de la ligne" valeur=nature options=options_nature requis=true/>
                        <ChampTexte id=format!("al-du-{etat}") libelle="Du" genre="date" valeur=du requis=true/>
                        <ChampTexte id=format!("al-au-{etat}") libelle="Au" genre="date" valeur=au requis=true/>
                        <ChampTexte id=format!("al-h-{etat}") libelle="Heures (facultatif)" valeur=heures inputmode="decimal"/>
                        <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Ajouter la ligne"</Bouton>
                    </form>
                }.into_any()
            }
        }}
    }
}
