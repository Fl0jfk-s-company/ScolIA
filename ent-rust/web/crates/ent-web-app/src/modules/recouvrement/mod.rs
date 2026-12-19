//! Relances graduées et plans d'apurement (socle 25, lots P6a et P6b) : espace famille `/web/mes-relances` (relances
//! reçues, demande et signature d'un plan par passkey) et comptabilité `/web/recouvrement` (balayage, relances à décider,
//! situations choisies, plans). Atteints depuis les pages « Factures » et « Comptabilité », sans entrée de menu propre.
//! Une relance n'est jamais envoyée seule : un humain décide ; les paliers 3 et 4 sont réservés à la direction (le
//! serveur tranche). Aucun frais de relance n'existe.

mod modele;

pub use modele::euros;

use chrono::NaiveDate;
use ent_types::paiements_recouvrement::{DossierRecouvrementDto, PlanDto, RelanceParcoursDto, SituationDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::webauthn;

use modele::{
    centimes_saisis, jour_recevable, libelle_etat_echeance, libelle_etat_plan, libelle_etat_relance,
    ton_etat_plan, ton_etat_relance, SITUATIONS,
};

pub const ADRESSE_MES_RELANCES: &str = "/web/mes-relances";
pub const ADRESSE_RECOUVREMENT: &str = "/web/recouvrement";

fn echec_navigateur(m: String) -> ApiError {
    ApiError::Invalide(m)
}

#[component]
pub fn PageRelancesFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        version.get();
        async { session::client().mes_relances().await }
    });
    view! {
        <Title text="Mes relances et plans de paiement"/>
        <EnTetePage titre="Mes relances et plans de paiement"
            sous_titre="Un souci pour régler ? Vous pouvez demander un plan de paiement échelonné".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match vue.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(v)) if v.relances.is_empty() && v.plans.is_empty() => view! {
                <EtatVide titre="Rien à régler" message="Aucune relance ni aucun plan de paiement à votre nom."/>
            }.into_any(),
            Some(Ok(v)) => view! {
                {v.relances.into_iter().map(|r| {
                    let foyer = r.foyer_id;
                    view! {
                        <section class="pile carte" aria-label=r.palier_libelle.clone()>
                            <h2 class="vs-section-titre">{r.palier_libelle.clone()}</h2>
                            <p>"Montant restant dû : "<strong>{euros(r.montant_du_centimes)}</strong>
                                {r.decide_le.map(|d| format!(" — envoyée le {}", d.format("%d/%m/%Y")))}</p>
                            {r.plan_possible.then(|| view! { <FormulaireDemandePlan foyer=foyer ecriture=ecriture/> })}
                        </section>
                    }
                }).collect_view()}
                {v.plans.into_iter().map(|p| view! { <CartePlan plan=p ecriture=ecriture famille=true/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn FormulaireDemandePlan(foyer: Uuid, ecriture: Ecriture) -> impl IntoView {
    let mensuel = RwSignal::new(String::new());
    let jour = RwSignal::new("5".to_string());
    let message = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let envoyer = move || {
        let (Some(c), Some(j)) = (centimes_saisis(&mensuel.get_untracked()), jour_recevable(&jour.get_untracked())) else {
            invalide.set(Some("Indiquez un montant mensuel et un jour du mois (de 1 à 28).".into()));
            return;
        };
        invalide.set(None);
        let m = message.get_untracked();
        ecriture.lancer(async move {
            let m = m.trim().to_string();
            session::client().plan_demander(foyer, c, j, (!m.is_empty()).then_some(m.as_str())).await?;
            Ok("Demande envoyée : la comptabilité vous répondra avec une proposition.".to_string())
        });
    };
    view! {
        <div class="pile">
            <ChampTexte id=format!("plan-mensuel-{foyer}") libelle="Ce que vous pouvez payer par mois (€)".to_string() valeur=mensuel requis=true inputmode="decimal"/>
            <ChampTexte id=format!("plan-jour-{foyer}") libelle="Jour du mois souhaité (1 à 28)".to_string() valeur=jour requis=true inputmode="numeric"/>
            <ChampTexte id=format!("plan-message-{foyer}") libelle="Un mot pour la comptabilité (facultatif)".to_string() valeur=message/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| envoyer())>"Demander un plan de paiement"</Bouton>
        </div>
    }
}

#[component]
fn CartePlan(plan: PlanDto, ecriture: Ecriture, famille: bool) -> impl IntoView {
    let id = plan.id;
    let signer = move || {
        ecriture.lancer(async move {
            let client = session::client();
            let defi = client.plan_defi(id).await?;
            let assertion = webauthn::signer_defi(&defi.options).await.map_err(echec_navigateur)?;
            client.plan_signer(id, defi.defi_id, assertion).await?;
            Ok("Plan signé.".to_string())
        });
    };
    let decision = move |nom: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client().plan_decision(id, nom, None).await?;
            Ok(message.to_string())
        });
    };
    let propose = plan.etat == "propose";
    let actif = plan.etat == "actif";
    let demande = plan.etat == "demande";
    let revocation_proposee = plan.revocation_proposee_le.is_some() && actif;
    let en_cours = demande || propose || actif;
    view! {
        <section class="pile carte" aria-label=format!("Plan de paiement de {}", plan.foyer)>
            <h2 class="vs-section-titre">{format!("Plan de paiement — {}", plan.foyer)}</h2>
            <p><Badge libelle=libelle_etat_plan(&plan.etat).to_string() ton=ton_etat_plan(&plan.etat)/>
                {plan.total_centimes.map(|t| format!(" — total {}", euros(t)))}</p>
            {plan.demande_mensuel_centimes.map(|m| view! {
                <p class="texte-attenue">{format!("Demande : {} par mois, le {} du mois.", euros(m), plan.demande_jour.unwrap_or(5))}</p>
            })}
            {(!plan.echeances.is_empty()).then(|| view! {
                <table class="tableau">
                    <caption class="ui-sr">"Échéancier"</caption>
                    <thead><tr><th>"N°"</th><th>"Date"</th><th>"Montant"</th><th>"État"</th></tr></thead>
                    <tbody>
                        {plan.echeances.iter().map(|e| view! {
                            <tr><td>{e.rang}</td><td>{e.date_echeance.format("%d/%m/%Y").to_string()}</td>
                                <td>{euros(e.montant_centimes)}</td><td>{libelle_etat_echeance(&e.etat)}</td></tr>
                        }).collect_view()}
                    </tbody>
                </table>
            })}
            {revocation_proposee.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Deux échéances manquées : la révocation du plan est proposée ; la direction décide.".to_string()/>
            })}
            {plan.motif.clone().map(|m| view! { <p class="texte-attenue">"Motif : "{m}</p> })}
            <div class="rangee">
                {(propose && famille).then(|| view! {
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| signer())>"Lire et signer (passkey)"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decision("refus", "Plan refusé."))>"Refuser"</Bouton>
                })}
                {(revocation_proposee && !famille).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decision("revocation", "Plan révoqué."))>"Révoquer"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decision("maintien", "Plan maintenu."))>"Maintenir"</Bouton>
                })}
                {(en_cours && !famille && !revocation_proposee).then(|| view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decision("annulation", "Plan annulé."))>"Annuler"</Bouton>
                })}
            </div>
            {(demande && !famille).then(|| view! {
                <FormulairePropositionPlan plan_id=id foyer=plan.foyer_id payeur=plan.payeur_user_id ecriture=ecriture/>
            })}
        </section>
    }
}

#[component]
fn FormulairePropositionPlan(plan_id: Uuid, foyer: Uuid, payeur: Uuid, ecriture: Ecriture) -> impl IntoView {
    let premiere = RwSignal::new(String::new());
    let nb = RwSignal::new("6".to_string());
    let invalide = RwSignal::new(None::<String>);
    let proposer = move || {
        let date = NaiveDate::parse_from_str(premiere.get_untracked().trim(), "%Y-%m-%d").ok();
        let n = nb.get_untracked().trim().parse::<i32>().ok().filter(|n| (1..=36).contains(n));
        let (Some(date), Some(n)) = (date, n) else {
            invalide.set(Some("Indiquez une première échéance (date) et un nombre d'échéances (1 à 36).".into()));
            return;
        };
        invalide.set(None);
        ecriture.lancer(async move {
            let c = serde_json::json!({
                "foyer_id": foyer, "payeur_user_id": payeur, "plan_id": plan_id,
                "premiere_echeance": date, "nb_echeances": n,
            });
            session::client().plan_proposer(c).await?;
            Ok("Plan proposé à la famille.".to_string())
        });
    };
    view! {
        <div class="pile">
            <ChampTexte id=format!("prop-date-{plan_id}") libelle="Première échéance".to_string() valeur=premiere genre="date" requis=true/>
            <ChampTexte id=format!("prop-nb-{plan_id}") libelle="Nombre d'échéances".to_string() valeur=nb requis=true inputmode="numeric"/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| proposer())>"Proposer le plan"</Bouton>
        </div>
    }
}

#[component]
pub fn PageRecouvrement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dossiers = LocalResource::new(move || {
        version.get();
        async { session::client().recouvrement_dossiers().await }
    });
    let plans = LocalResource::new(move || {
        version.get();
        async { session::client().plans().await }
    });
    let balayer = move || {
        ecriture.lancer(async move {
            let b = session::client().recouvrement_balayage().await?;
            session::client().plans_suivi().await?;
            Ok(format!("{} relance(s) proposée(s), {} suspendue(s). Rien n'est envoyé sans votre décision.", b.propositions, b.suspendus))
        });
    };
    view! {
        <Title text="Relances et plans d'apurement"/>
        <EnTetePage titre="Relances et plans d'apurement"
            sous_titre="Les relances sont proposées, jamais envoyées seules ; les paliers 3 et 4 relèvent de la direction".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        <div class="rangee">
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| balayer())>"Actualiser les propositions"</Bouton>
        </div>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des dossiers…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <ent_web_ui::AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun impayé" message="Aucun dossier de recouvrement n'est ouvert."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|d| view! { <CarteDossier dossier=d ecriture=ecriture/> }).collect_view().into_any(),
        }}
        <h2 class="vs-section-titre">"Plans d'apurement"</h2>
        {move || match plans.get() {
            Some(Ok(l)) => l.into_iter().map(|p| view! { <CartePlan plan=p ecriture=ecriture famille=false/> }).collect_view().into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn CarteDossier(dossier: DossierRecouvrementDto, ecriture: Ecriture) -> impl IntoView {
    let foyer = dossier.foyer_id;
    view! {
        <section class="pile carte" aria-label=format!("Dossier {}", dossier.foyer)>
            <h2 class="vs-section-titre">{dossier.foyer.clone()}</h2>
            <p>"Dû : "<strong>{euros(dossier.montant_du_centimes)}</strong>
                {format!(" — plus ancienne échéance le {}", dossier.plus_ancienne_echeance.format("%d/%m/%Y"))}</p>
            {dossier.prescription_alerte.then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Prescription le {} : décidez avant cette date.", dossier.prescription_le.format("%d/%m/%Y"))/>
            })}
            {dossier.situations.iter().filter(|s| s.fin_le.is_none()).cloned().map(|s| view! { <LigneSituation situation=s ecriture=ecriture/> }).collect_view()}
            {dossier.relances.into_iter().map(|r| view! { <LigneRelance relance=r ecriture=ecriture/> }).collect_view()}
            <FormulaireSituation foyer=foyer ecriture=ecriture/>
        </section>
    }
}

#[component]
fn LigneRelance(relance: RelanceParcoursDto, ecriture: Ecriture) -> impl IntoView {
    let id = relance.id;
    let motif = RwSignal::new(String::new());
    let proposee = relance.etat == "proposee";
    let envoyer = move || {
        ecriture.lancer(async move {
            session::client().relance_envoyer(id, None).await?;
            Ok("Relance envoyée au payeur.".to_string())
        });
    };
    let annuler = move || {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client().relance_annuler(id, m.trim()).await?;
            Ok("Relance annulée.".to_string())
        });
    };
    view! {
        <div class="pile">
            <p><Badge libelle=libelle_etat_relance(&relance.etat).to_string() ton=ton_etat_relance(&relance.etat)/>
                " "{relance.palier_libelle.clone()}{format!(" — {} de retard, prévue le {}", relance.jours_retard, relance.envoi_prevu_le.format("%d/%m/%Y"))}</p>
            {relance.decision_direction_requise.then(|| view! { <p class="texte-attenue">"Décision de la direction requise."</p> })}
            {relance.suspendue_par.clone().map(|m| view! { <Alerte niveau=Niveau::Info titre=format!("Suspendue : {m}")/> })}
            {(proposee && !relance.suspendue).then(|| view! {
                <ChampTexte id=format!("relance-motif-{id}") libelle="Motif (obligatoire pour annuler)".to_string() valeur=motif/>
                <div class="rangee">
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| envoyer())>"Envoyer"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| annuler())>"Annuler"</Bouton>
                </div>
            })}
        </div>
    }
}

#[component]
fn LigneSituation(situation: SituationDto, ecriture: Ecriture) -> impl IntoView {
    let id = situation.id;
    let clore = move || {
        ecriture.lancer(async move {
            session::client().situation_clore(id, None).await?;
            Ok("Situation terminée.".to_string())
        });
    };
    view! {
        <div class="rangee">
            <Alerte niveau=Niveau::Info titre=format!("Situation : {} — {}", situation.libelle, situation.motif)/>
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| clore())>"Terminer la situation"</Bouton>
        </div>
    }
}

#[component]
fn FormulaireSituation(foyer: Uuid, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new("difficulte".to_string());
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let poser = move || {
        let (c, m) = (code.get_untracked(), motif.get_untracked());
        if m.trim().is_empty() {
            invalide.set(Some("Le motif est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().situation_poser(foyer, &c, m.trim(), None).await?;
            Ok("Situation enregistrée : les relances sont suspendues.".to_string())
        });
    };
    let options = SITUATIONS.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Choisir une situation pour ce foyer"</summary>
            <Selection id=format!("sit-code-{foyer}") libelle="Situation" valeur=code options=options/>
            <ChampTexte id=format!("sit-motif-{foyer}") libelle="Motif".to_string() valeur=motif requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| poser())>"Enregistrer la situation"</Bouton>
        </details>
    }
}
