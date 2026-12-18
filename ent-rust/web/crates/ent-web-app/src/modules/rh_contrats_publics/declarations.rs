//! Formulaires de la page « Contrats de l'EPLE » (socle 49, RH25) : ouvrir le suivi d'un contrat (AED, AESH, PEC, vacation),
//! affecter un élève à un AESH. La personne et l'élève se choisissent **par leur nom** ; aucun identifiant n'est saisi ni
//! affiché. Aucune donnée médicale : l'AESH est suivi par élève, sans diagnostic.

use ent_types::paie_rh::EngagementAgentDto;
use ent_types::personnels::AgentResumeDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{composer_affectation, composer_suivi, libelle_engagement, CADRES};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Ouvrir le suivi d'un contrat : personne, puis engagement, puis cadre et dates.
#[component]
pub fn OuvrirSuivi(ecriture: Ecriture) -> impl IntoView {
    let annuaire = LocalResource::new(|| async {
        let mut a = session::client().absp_annuaire().await?;
        a.retain(|x| x.etat == "actif");
        a.sort_by(|x, y| x.nom_affiche.cmp(&y.nom_affiche));
        Ok::<Vec<AgentResumeDto>, ApiError>(a)
    });
    view! {
        <section class="rhe-section" aria-labelledby="cp-ouvrir">
            <h2 id="cp-ouvrir" class="vs-section-titre">"Ouvrir le suivi d'un contrat"</h2>
            {move || match annuaire.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'annuaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
                Some(Ok(a)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(a.into_iter().map(|x| (x.agent_id.to_string(), x.nom_affiche)));
                    view! { <FormulaireSuivi ecriture=ecriture agents=options/> }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn FormulaireSuivi(ecriture: Ecriture, agents: Vec<(String, String)>) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let engagement = RwSignal::new(String::new());
    let cadre = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let anciennete = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    // Changer de personne efface l'engagement choisi : il ne peut pas rester celui d'une autre personne.
    Effect::new(move |_| {
        let _ = agent.get();
        engagement.set(String::new());
    });
    let engagements = LocalResource::new(move || {
        let a = agent.get();
        async move {
            match Uuid::parse_str(&a) {
                Ok(id) => {
                    session::client()
                        .rh_engagements_agent(id, aujourdhui())
                        .await
                }
                Err(_) => Ok(Vec::<EngagementAgentDto>::new()),
            }
        }
    });
    let mut options_cadre = vec![(String::new(), "Choisir…".to_string())];
    options_cadre.extend(CADRES.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = composer_suivi(
            &engagement.get_untracked(),
            &cadre.get_untracked(),
            &debut.get_untracked(),
            &anciennete.get_untracked(),
            &heures.get_untracked(),
        );
        ecriture.lancer(async move {
            let (e, c, d, a, h) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_declarer_suivi_public(e, &c, d, a, h)
                .await?;
            engagement.set(String::new());
            debut.set(String::new());
            anciennete.set(String::new());
            heures.set(String::new());
            Ok("Suivi du contrat ouvert.".to_string())
        });
    };
    view! {
        <form class="rhe-actions" on:submit=envoyer novalidate=true>
            <Selection id="os-agent" libelle="Personne" valeur=agent options=agents requis=true/>
            {move || match engagements.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des engagements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| engagements.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(l.into_iter().map(|g| (g.engagement_id.to_string(), libelle_engagement(&g.nature_engagement, g.du, g.au))));
                    view! { <Selection id="os-engagement" libelle="Engagement" valeur=engagement options=options requis=true/> }.into_any()
                }
            }}
            <Selection id="os-cadre" libelle="Cadre" valeur=cadre options=options_cadre requis=true/>
            <ChampTexte id="os-debut" libelle="Début du cumul de services" genre="date" valeur=debut requis=true/>
            <ChampTexte id="os-anc" libelle="Ancienneté antérieure en jours (facultatif)" valeur=anciennete inputmode="numeric"/>
            <ChampTexte id="os-heures" libelle="Heures annuelles de référence (facultatif)" valeur=heures inputmode="numeric"/>
            <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Ouvrir le suivi"</Bouton>
        </form>
    }
}

/// Affecter un élève à un AESH : l'élève se cherche par son nom.
#[component]
pub fn AffecterEleve(suivi: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let choisi = eleve.get_untracked();
        let saisie = composer_affectation(
            &du.get_untracked(),
            &au.get_untracked(),
            &heures.get_untracked(),
        );
        ecriture.lancer(async move {
            let (e, _) =
                choisi.ok_or_else(|| ApiError::Invalide("Choisissez l'élève.".to_string()))?;
            let (d, f, m) = saisie.map_err(ApiError::Invalide)?;
            session::client()
                .rh_affecter_aesh(suivi, e, d, f, m)
                .await?;
            eleve.set(None);
            du.set(String::new());
            au.set(String::new());
            heures.set(String::new());
            ouvert.set(false);
            Ok("Élève affecté à l'AESH.".to_string())
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>"Affecter un élève"</Bouton>
        {move || ouvert.get().then(|| view! {
            <form class="rhe-actions" on:submit=envoyer novalidate=true>
                {move || match eleve.get() {
                    Some((_, nom)) => view! { <p>{format!("Élève : {nom}")}</p> }.into_any(),
                    None => view! {
                        <RechercheEleve id=format!("af-eleve-{suivi}") libelle="Élève" on_choisir=Callback::new(move |(id, nom)| eleve.set(Some((id, nom))))/>
                    }.into_any(),
                }}
                <ChampTexte id=format!("af-du-{suivi}") libelle="Du" genre="date" valeur=du requis=true/>
                <ChampTexte id=format!("af-au-{suivi}") libelle="Au (facultatif)" genre="date" valeur=au/>
                <ChampTexte id=format!("af-h-{suivi}") libelle="Heures par semaine" valeur=heures requis=true inputmode="decimal"/>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer l'affectation"</Bouton>
            </form>
        })}
    }
}
