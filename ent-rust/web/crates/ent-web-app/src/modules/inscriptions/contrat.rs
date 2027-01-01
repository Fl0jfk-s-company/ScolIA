//! Contrat de scolarisation d'un dossier d'admission : proposé par le secrétariat, lu et signé par la famille.

use ent_web_api::{ClientPreinscription, ContratDto, PropositionContratBody, SignatureContratBody};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn facultatif(s: RwSignal<String>) -> Option<String> {
    let v = s.get_untracked().trim().to_string();
    (!v.is_empty()).then_some(v)
}

#[component]
fn Texte(contrat: ContratDto) -> impl IntoView {
    view! {
        <details>
            <summary>"Lire le contrat"</summary>
            <div style="white-space: pre-wrap">{contrat.texte}</div>
        </details>
        {contrat.signe_le.map(|le| view! {
            <p>{format!("Signé par {} le {}.", contrat.signataire_nom.unwrap_or_default(), date_heure_paris(le))}</p>
        })}
    }
}

#[component]
pub fn PanneauContrat(dossier_id: Uuid, admis: bool) -> impl IntoView {
    let contrat =
        LocalResource::new(
            move || async move { session::client().contrat_dossier(dossier_id).await },
        );
    let contribution = RwSignal::new(String::new());
    let modalites = RwSignal::new(String::new());
    let acompte = RwSignal::new(String::new());
    let preavis = RwSignal::new(String::new());
    let options = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| contrat.refetch()));
    let proposer = Callback::new(move |_| {
        let b = PropositionContratBody {
            contribution: facultatif(contribution),
            modalites: facultatif(modalites),
            acompte: facultatif(acompte),
            preavis: facultatif(preavis),
            options: facultatif(options),
        };
        ecriture.lancer(async move {
            session::client()
                .proposer_contrat(dossier_id, &b)
                .await
                .map(|_| "Contrat proposé : la famille reçoit un message.".to_string())
        });
    });
    view! {
        <section class="pile carte" aria-labelledby="ins-contrat">
            <h4 id="ins-contrat">"Contrat de scolarisation"</h4>
            {move || match contrat.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du contrat…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contrat.refetch())/>
                }.into_any(),
                Some(Ok(c)) => {
                    let signe = c.as_ref().is_some_and(|c| c.signe_le.is_some());
                    let existe = c.is_some();
                    view! {
                        {c.map(|c| view! { <Texte contrat=c/> })}
                        {(admis && !signe).then(|| view! {
                            <details>
                                <summary>{if existe { "Proposer une nouvelle version" } else { "Préparer le contrat" }}</summary>
                                <ChampTexte id="ins-contrat-contribution" libelle="Contribution des familles pour l'année (facultatif)" valeur=contribution/>
                                <ZoneTexte id="ins-contrat-modalites" libelle="Modalités de paiement (facultatif)" valeur=modalites/>
                                <ChampTexte id="ins-contrat-acompte" libelle="Acompte versé (facultatif)" valeur=acompte/>
                                <ChampTexte id="ins-contrat-options" libelle="Options et services choisis (facultatif)" valeur=options/>
                                <ChampTexte id="ins-contrat-preavis" libelle="Préavis de résiliation (facultatif)" valeur=preavis/>
                                <Bouton variante=Variante::Primaire on_click=proposer>"Proposer à la famille"</Bouton>
                            </details>
                        })}
                        {(!admis && !existe).then(|| view! { <p>"Le contrat se propose une fois l'élève admis."</p> })}
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
pub fn ContratFamille(
    client: RwSignal<ClientPreinscription>,
    dossier: Uuid,
    apres: Callback<()>,
) -> impl IntoView {
    let contrat = LocalResource::new(move || {
        let c = client.get();
        async move { c.contrat_famille(dossier).await }
    });
    let nom = RwSignal::new(String::new());
    let accepte = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    move || {
        match contrat.get() {
            // Aucun contrat proposé, ou lecture en échec : le reste du dossier garde sa page.
            Some(Ok(Some(c))) => {
                let signe = c.signe_le.is_some();
                let empreinte = StoredValue::new(c.empreinte.clone());
                let signer = Callback::new(move |_| {
                    erreur.set(None);
                    let b = SignatureContratBody {
                        nom: nom.get_untracked(),
                        empreinte: empreinte.get_value(),
                        accepte: accepte.get_untracked(),
                    };
                    let cl = client.get_untracked();
                    spawn_local(async move {
                        match cl.signer_contrat(dossier, &b).await {
                            Ok(_) => {
                                contrat.refetch();
                                apres.run(());
                            }
                            Err(e) => erreur.set(Some(e.message_utilisateur())),
                        }
                    });
                });
                view! {
                <section class="pile carte" aria-labelledby="pi-contrat">
                    <h3 id="pi-contrat">"Contrat de scolarisation"</h3>
                    <Texte contrat=c/>
                    {(!signe).then(|| view! {
                        <ChampTexte id="pi-contrat-nom" libelle="Votre nom et votre prénom" valeur=nom/>
                        <Case id="pi-contrat-accord" libelle="J'ai lu le contrat et je l'accepte" coche=accepte/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Primaire on_click=signer>"Signer le contrat"</Bouton>
                    })}
                </section>
            }
            .into_any()
            }
            _ => ().into_any(),
        }
    }
}
