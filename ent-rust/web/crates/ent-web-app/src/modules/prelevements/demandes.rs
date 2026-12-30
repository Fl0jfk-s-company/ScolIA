//! Report d'échéance ou difficulté signalés par la famille, et réponse de la comptabilité (socle 25, PAY-216, PAY-217).

use ent_types::paiements_demandes::{DemandeDto, DemanderBody, ReglageDemandesDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::euros;
use crate::modules::attestations::modele::analyser_date;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn statut(s: &str) -> (&'static str, TonEtat) {
    match s {
        "acceptee" => ("Acceptée", TonEtat::Ok),
        "refusee" => ("Non retenue", TonEtat::Mal),
        "levee" => ("Retenue levée", TonEtat::Neutre),
        _ => ("En attente", TonEtat::Avertissement),
    }
}

fn resume(d: &DemandeDto) -> String {
    let quoi = match d.date_retenue.or(d.date_souhaitee) {
        Some(j) if d.nature == "report" || d.date_retenue.is_some() => {
            format!("Report au {}", j.format("%d/%m/%Y"))
        }
        _ => "Difficulté signalée".to_string(),
    };
    format!(
        "{quoi} — facture {}, {} du {} ({})",
        d.facture_numero,
        d.echeance_libelle,
        d.echeance_date.format("%d/%m/%Y"),
        euros(d.montant_centimes)
    )
}

#[component]
pub fn SectionDemandesFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mes_demandes_paiement().await }
    });
    view! {
        <section class="pile" aria-labelledby="dem-famille">
            <h2 id="dem-famille" class="vs-section-titre">"Une échéance vous pose problème ?"</h2>
            <p>"Prévenez avant le prélèvement : rien ne sera envoyé à votre banque tant que la comptabilité n'a pas répondu, sans frais."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(m)) => {
                    let reports = m.reports_restants;
                    let max = m.report_jours_max;
                    let echeances = m.echeances.into_iter().map(|e| {
                        let id = e.echeance_id;
                        let date = RwSignal::new(String::new());
                        let message = RwSignal::new(String::new());
                        let erreur = RwSignal::new(None::<String>);
                        let envoyer = move |nature: &'static str| {
                            let mut souhaitee = None;
                            if nature == "report" {
                                match analyser_date(&date.get_untracked()) {
                                    Ok(d) => souhaitee = d,
                                    Err(m) => { erreur.set(Some(m.to_string())); return; }
                                }
                                if souhaitee.is_none() {
                                    erreur.set(Some("Indiquez la nouvelle date.".to_string()));
                                    return;
                                }
                            }
                            erreur.set(None);
                            let b = DemanderBody {
                                echeance_id: id,
                                nature: nature.to_string(),
                                date_souhaitee: souhaitee,
                                message: message.get_untracked(),
                            };
                            ecriture.lancer(async move {
                                session::client().demander_paiement(&b).await?;
                                Ok("Demande transmise à la comptabilité.".to_string())
                            });
                        };
                        view! {
                            <div class="pile carte" role="group" aria-label=format!("Échéance {}", e.libelle)>
                                <p><strong>{format!("{} — {}", e.facture_numero, e.libelle)}</strong>
                                    {format!(" : {} le {}", euros(e.reste_centimes), e.date_echeance.format("%d/%m/%Y"))}</p>
                                <ChampTexte id=format!("dem-message-{id}") libelle="Message à la comptabilité (facultatif)".to_string() valeur=message requis=false/>
                                {(reports > 0).then(|| view! {
                                    <ChampTexte id=format!("dem-date-{id}") libelle=format!("Nouvelle date (JJ/MM/AAAA, {max} jours au plus après l'échéance)") valeur=date requis=false/>
                                })}
                                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                                <div class="rangee">
                                    {(reports > 0).then(|| view! {
                                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_click=Callback::new(move |_| envoyer("report"))>"Demander ce report"</Bouton>
                                    })}
                                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| envoyer("prevenance"))>"Je ne pourrai pas payer à cette date"</Bouton>
                                </div>
                            </div>
                        }
                    }).collect_view();
                    let suivi = m.demandes.into_iter().map(|d| {
                        let (l, t) = statut(&d.statut);
                        view! {
                            <div class="pile carte">
                                <p><Badge libelle=l.to_string() ton=t/>" "{resume(&d)}</p>
                                {d.reponse.map(|r| view! { <p class="texte-attenue">"Réponse : "{r}</p> })}
                            </div>
                        }
                    }).collect_view();
                    view! { {echeances}{suivi} }.into_any()
                }
            }}
        </section>
    }
}

#[component]
pub fn SectionDemandesPersonnel() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().demandes_paiement().await }
    });
    let reglage = LocalResource::new(move || {
        version.get();
        async { session::client().demandes_reglage().await }
    });
    view! {
        <section class="pile carte" aria-labelledby="dem-compta">
            <h2 id="dem-compta" class="vs-section-titre">"Demandes des familles (report, difficulté)"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Les familles n'ont rien signalé."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|d| view! { <CarteDemande d=d ecriture=ecriture/> }).collect_view().into_any(),
            }}
            {move || reglage.get().and_then(Result::ok).map(|r| view! { <Reglage r=r ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn CarteDemande(d: DemandeDto, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = d.id;
    let (libelle, ton) = statut(&d.statut);
    let attente = d.statut == "en_attente";
    let reponse = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let acceptee = d.statut == "acceptee";
    let decider = move |accepter: bool| {
        let r = reponse.get_untracked();
        let retenue = match analyser_date(&date.get_untracked()) {
            Ok(d) => d,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .demande_paiement_decider(id, accepter, r.trim(), retenue)
                .await?;
            Ok("Réponse envoyée à la famille.".to_string())
        });
    };
    let lever = move || {
        let r = reponse.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .demande_paiement_lever(id, r.trim())
                .await?;
            Ok("Retenue levée : la famille est prévenue.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Demande de {}", d.foyer)>
            <p><Badge libelle=libelle.to_string() ton=ton/>" "<strong>{d.foyer.clone()}</strong>" — "{resume(&d)}</p>
            {(!d.message.is_empty()).then(|| view! { <p>"« "{d.message.clone()}" »"</p> })}
            {d.reponse.clone().map(|r| view! { <p class="texte-attenue">"Réponse : "{r}</p> })}
            {attente.then(|| view! {
                <ChampTexte id=format!("dem-reponse-{id}") libelle="Réponse (obligatoire pour refuser)".to_string() valeur=reponse requis=false/>
                <ChampTexte id=format!("dem-retenue-{id}") libelle="Date retenue en acceptant (JJ/MM/AAAA, facultatif)".to_string() valeur=date requis=false/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="rangee">
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
                </div>
            })}
            {acceptee.then(|| view! {
                <ChampTexte id=format!("dem-levee-{id}") libelle="Motif de la levée".to_string() valeur=reponse requis=false/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| lever())>"Lever la retenue"</Bouton>
            })}
        </div>
    }
}

#[component]
fn Reglage(r: ReglageDemandesDto, ecriture: Ecriture) -> impl IntoView {
    let nb = RwSignal::new(r.reports_par_an.to_string());
    let jours = RwSignal::new(r.report_jours_max.to_string());
    let invalide = RwSignal::new(None::<String>);
    let enregistrer = move || {
        let (Ok(a), Ok(j)) = (
            nb.get_untracked().trim().parse::<i16>(),
            jours.get_untracked().trim().parse::<i16>(),
        ) else {
            invalide.set(Some("Saisissez deux nombres.".to_string()));
            return;
        };
        invalide.set(None);
        let n = ReglageDemandesDto {
            reports_par_an: a,
            report_jours_max: j,
        };
        ecriture.lancer(async move {
            session::client().demandes_regler(&n).await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Réglage des reports"</summary>
            <ChampTexte id="dem-nb".to_string() libelle="Reports par an et par foyer".to_string() valeur=nb requis=true/>
            <ChampTexte id="dem-jours".to_string() libelle="Report maximal, en jours".to_string() valeur=jours requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| enregistrer())>"Enregistrer"</Bouton>
        </details>
    }
}
