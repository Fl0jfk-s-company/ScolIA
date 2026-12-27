//! Formation côté direction : demandes et décisions, inscriptions aux sessions, attestations, OPCO, plan annuel.

use chrono::Datelike;
use ent_types::paie_rh::{DemanderFormationBody, FormationDto, PlanFormationDto};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    libelle_etat_formation, libelle_opco, lire_cout, lire_date, phrase_date, phrase_euros, sessions,
};
use super::Noms;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Saisie d'une demande de formation (côté direction comme côté salarié).
#[derive(Clone, Copy)]
pub(super) struct Saisie {
    pub intitule: RwSignal<String>,
    pub organisme: RwSignal<String>,
    pub heures: RwSignal<String>,
    pub cout: RwSignal<String>,
    pub annee: RwSignal<String>,
}

impl Saisie {
    pub fn vide() -> Self {
        Self {
            intitule: RwSignal::new(String::new()),
            organisme: RwSignal::new(String::new()),
            heures: RwSignal::new(String::new()),
            cout: RwSignal::new(String::new()),
            annee: RwSignal::new(aujourdhui().year().to_string()),
        }
    }

    pub fn corps(&self) -> Result<DemanderFormationBody, ApiError> {
        let organisme = self.organisme.get_untracked().trim().to_string();
        Ok(DemanderFormationBody {
            intitule: self.intitule.get_untracked().trim().to_string(),
            organisme: (!organisme.is_empty()).then_some(organisme),
            heures: self
                .heures
                .get_untracked()
                .trim()
                .parse()
                .map_err(|_| ApiError::Invalide("Indiquez la durée en heures.".into()))?,
            cout_centimes: lire_cout(&self.cout.get_untracked()).map_err(ApiError::Invalide)?,
            souhaitee_du: None,
            annee_plan: self
                .annee
                .get_untracked()
                .trim()
                .parse()
                .map_err(|_| ApiError::Invalide("Indiquez l'année du plan.".into()))?,
            entretien_id: None,
        })
    }
}

#[component]
pub(super) fn ChampsDemande(prefixe: &'static str, saisie: Saisie) -> impl IntoView {
    view! {
        <ChampTexte id=format!("{prefixe}-intitule") libelle="Intitulé" valeur=saisie.intitule requis=true/>
        <ChampTexte id=format!("{prefixe}-organisme") libelle="Organisme (facultatif)" valeur=saisie.organisme/>
        <ChampTexte id=format!("{prefixe}-heures") libelle="Durée en heures" valeur=saisie.heures inputmode="numeric"/>
        <ChampTexte id=format!("{prefixe}-cout") libelle="Coût en euros (facultatif)" valeur=saisie.cout inputmode="decimal"/>
        <ChampTexte id=format!("{prefixe}-annee") libelle="Année du plan" valeur=saisie.annee inputmode="numeric"/>
    }
}

#[component]
pub fn Formation(noms: Noms, options: Vec<(String, String)>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noms = StoredValue::new(noms);
    let annee = RwSignal::new(aujourdhui().year().to_string());
    let plan = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move {
            let a: i32 = a
                .trim()
                .parse()
                .map_err(|_| ApiError::Invalide("Indiquez une année.".into()))?;
            session::client().rh_plan_formation(a).await
        }
    });
    let salarie = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let saisie = Saisie::vide();
    let ajouter = Callback::new(move |_| {
        let s = salarie.get_untracked();
        let corps = saisie.corps();
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            session::client().rh_demander_formation(s, &corps?).await?;
            Ok("Demande de formation enregistrée.".to_string())
        });
    });
    view! {
        <section class="rhe-section" aria-labelledby="form-titre">
            <h2 id="form-titre" class="vs-section-titre">"Plan de développement des compétences"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="form-annee" libelle="Année du plan" valeur=annee inputmode="numeric"/>
            {move || match plan.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du plan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <Plan plan=p noms=noms ecriture=ecriture/> }.into_any(),
            }}
            <div class="rhe-formulaire" role="group" aria-label="Saisir une demande de formation">
                <strong>"Saisir une demande pour un salarié"</strong>
                <Selection id="form-salarie" libelle="Salarié" valeur=salarie options=options/>
                <ChampsDemande prefixe="form" saisie=saisie/>
                <Bouton en_cours=ecriture.en_cours on_click=ajouter>"Enregistrer la demande"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Plan(plan: PlanFormationDto, noms: StoredValue<Noms>, ecriture: Ecriture) -> impl IntoView {
    let nom = move |id: Uuid| noms.with_value(|n| n.get(&id).cloned().unwrap_or_default());
    let liste_sessions = sessions(&plan.demandes);
    view! {
        <p>{format!("Accepté : {} et {} h.", phrase_euros(plan.budget_accepte_centimes), plan.heures_acceptees)}</p>
        {if plan.demandes.is_empty() {
            view! { <EtatVide titre="Aucune demande" message="Aucune demande pour cette année."/> }.into_any()
        } else {
            view! {
                <ul class="rhe-liste">
                    {plan.demandes.into_iter().map(|f| {
                        let qui = nom(f.salarie_id);
                        view! { <Demande demande=f qui=qui ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(!liste_sessions.is_empty()).then(|| view! {
            <h3>"Sessions"</h3>
            <ul class="rhe-liste">
                {liste_sessions.into_iter().map(|s| view! {
                    <li class="rhe-ligne">
                        <strong>{s.intitule}</strong>
                        <span>{format!("Du {} au {}", phrase_date(s.du), phrase_date(s.au))}</span>
                        <span class="texte-attenue">{s.inscrits.into_iter().map(nom).collect::<Vec<_>>().join(", ")}</span>
                    </li>
                }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn Demande(demande: FormationDto, qui: String, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let attestee = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let demandee = demande.etat == "demandee";
    let acceptee = demande.etat == "acceptee" || demande.etat == "inscrite";
    let inscrite = demande.etat == "inscrite";
    let annulable = demandee || acceptee;
    let opco_suivable = annulable || demande.etat == "realisee";
    let decider = move |accepter: bool| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            let m = (!accepter).then_some(m.trim());
            session::client()
                .rh_decider_formation(id, accepter, m)
                .await?;
            Ok(if accepter {
                "Demande acceptée."
            } else {
                "Demande refusée."
            }
            .to_string())
        });
    };
    let inscrire = Callback::new(move |_| {
        let (d, a) = (du.get_untracked(), au.get_untracked());
        ecriture.lancer(async move {
            let d = lire_date(&d, "le début de la session").map_err(ApiError::Invalide)?;
            let a = lire_date(&a, "la fin de la session").map_err(ApiError::Invalide)?;
            session::client().rh_inscrire_formation(id, d, a).await?;
            Ok("Inscription enregistrée.".to_string())
        });
    });
    let opco = move |etat: &'static str| {
        ecriture.lancer(async move {
            session::client().rh_opco_formation(id, etat).await?;
            Ok("Prise en charge OPCO mise à jour.".to_string())
        });
    };
    view! {
        <li class="rhe-ligne">
            <strong>{demande.intitule}</strong>
            <span>{qui}</span>
            <span class="texte-attenue">{format!("{} h, {}", demande.heures, phrase_euros(demande.cout_centimes))}</span>
            <span>{libelle_etat_formation(&demande.etat)}</span>
            <span class="texte-attenue">{libelle_opco(&demande.opco_etat)}</span>
            {demande.motif_refus.map(|m| view! { <span class="texte-attenue">{format!("Motif : {m}")}</span> })}
            {demandee.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                <ChampTexte id=format!("f-motif-{id}") libelle="Motif en cas de refus" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
            })}
            {acceptee.then(|| view! {
                <ChampTexte id=format!("f-du-{id}") libelle="Session du" valeur=du genre="date"/>
                <ChampTexte id=format!("f-au-{id}") libelle="au" valeur=au genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=inscrire>"Inscrire à la session"</Bouton>
            })}
            {inscrite.then(|| view! {
                <ChampTexte id=format!("f-att-{id}") libelle="Attestation de suivi du" valeur=attestee genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let d = attestee.get_untracked();
                    ecriture.lancer(async move {
                        let d = lire_date(&d, "la date de l'attestation").map_err(ApiError::Invalide)?;
                        session::client().rh_attester_formation(id, d).await?;
                        Ok("Formation réalisée.".to_string())
                    });
                })>"Attestation reçue"</Bouton>
            })}
            {opco_suivable.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| opco("demandee"))>"OPCO demandée"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| opco("accordee"))>"OPCO accordée"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| opco("refusee"))>"OPCO refusée"</Bouton>
            })}
            {annulable.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rh_annuler_formation(id).await?;
                        Ok("Demande annulée.".to_string())
                    });
                })>"Annuler"</Bouton>
            })}
        </li>
    }
}
