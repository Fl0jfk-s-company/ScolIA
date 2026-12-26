//! Procédure disciplinaire : gestes complémentaires du dossier (personne qui assiste l'élève, droit de se taire
//! expliqué, référent PPS, protection fonctionnelle, pièces consultables, annulation de la sanction).
//!
//! Le serveur décide des droits et des états ; l'écran montre son refus tel quel.

use ent_types::discipline_d3::ProcedureDto;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::libelle_piece;
use super::modele_d3::{est_close, motif_recevable};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn ComplementsProcedure(p: ProcedureDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = p.id;
    let close = est_close(&p.etat);
    let conduit = move || moteur.get().a("discipline.procedures.engager");
    // Le serveur permet aussi cette trace à qui lit les procédures et traite les incidents.
    let trace_silence = move || {
        let m = moteur.get();
        m.a("discipline.procedures.engager")
            || (m.a("discipline.procedures.lire") && m.a("discipline.incidents.traiter"))
    };
    let silence_le = p.silence_explique_le;
    let referent_le = p.referent_pps_informe_le;
    let incidents = StoredValue::new(p.incidents.clone());
    let sanction = p
        .sanction
        .as_ref()
        .filter(|s| s.etat == "prononcee" || s.etat == "notifiee")
        .map(|s| (s.id, s.numero.clone()));
    let sanction = StoredValue::new(sanction);
    let silence = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_silence_explique(id)
                .await
                .map(|_| "Explication du droit de se taire enregistrée.".to_string())
        });
    };
    let referent = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_referent_pps(id)
                .await
                .map(|_| "Information du référent enregistrée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="proc-protections">
            <h2 id="proc-protections" class="dis-titre-section">"Garanties et protections"</h2>
            {silence_le.map(|d| view! {
                <p class="texte-attenue">{format!("Droit de se taire expliqué le {}", date_heure_paris(d))}</p>
            })}
            {referent_le.map(|d| view! {
                <p class="texte-attenue">{format!("Référent PPS informé le {}", date_heure_paris(d))}</p>
            })}
            <div class="dis-actions">
                {move || (!close && silence_le.is_none() && trace_silence()).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(silence)>"Droit de se taire expliqué à l'élève"</Bouton>
                })}
                {move || (!close && referent_le.is_none() && conduit()).then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(referent)>"Référent PPS informé (élève avec PPS)"</Bouton>
                })}
                {move || (!close && conduit()).then(|| view! { <DialogueAssistant id=id ecriture=ecriture/> })}
            </div>
            {move || conduit().then(|| view! {
                <ProtectionFonctionnelle id=id incidents=incidents.get_value() ecriture=ecriture/>
            })}
        </section>
        <DossierPartageable id=id/>
        {move || {
            let habilite = conduit() && moteur.get().a("sanctions.prononcer");
            sanction.get_value().filter(|_| habilite).map(|(s, numero)| view! {
                <AnnulerSanction id=s numero=numero ecriture=ecriture/>
            })
        }}
    }
}

#[component]
fn DialogueAssistant(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let nom = RwSignal::new(String::new());
    let qualite = RwSignal::new(String::new());
    let confirmer = move |_| {
        let n = nom.get().trim().to_string();
        let q = qualite.get().trim().to_string();
        if n.is_empty() || q.is_empty() {
            ecriture.erreur.set(Some(
                "Indiquez le nom et la qualité de la personne.".to_string(),
            ));
            return;
        }
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client()
                .discipline_ajouter_assistant(id, &n, &q)
                .await
                .map(|_| "Personne ajoutée aux destinataires.".to_string())
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Ajouter une personne qui assiste l'élève"</Bouton>
        <Dialogue ouvert=ouvert titre="Personne qui assiste l'élève".to_string() id=format!("proc-assistant-{id}")>
            <ChampTexte id=format!("proc-assist-nom-{id}") libelle="Nom".to_string() valeur=nom requis=true/>
            <ChampTexte id=format!("proc-assist-qualite-{id}") libelle="Qualité (avocat, délégué, proche…)".to_string() valeur=qualite requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Ajouter"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Personnels victimes des incidents rattachés : la protection fonctionnelle se propose à chacun.
#[component]
fn ProtectionFonctionnelle(id: Uuid, incidents: Vec<Uuid>, ecriture: Ecriture) -> impl IntoView {
    let victimes = LocalResource::new(move || {
        let incidents = incidents.clone();
        async move {
            let mut v: Vec<(Uuid, String)> = Vec::new();
            for i in incidents {
                let fiche = session::client().discipline_incident(i).await?;
                for x in fiche.impliques {
                    if x.actif && x.role == "victime" {
                        if let Some(p) = x.personne_id {
                            if !v.iter().any(|(q, _)| *q == p) {
                                v.push((p, x.designation));
                            }
                        }
                    }
                }
            }
            Ok::<_, ent_web_api::ApiError>(v)
        }
    });
    view! {
        {move || match victimes.get() {
            None => view! { <Squelette lignes=1 libelle="Recherche des personnels victimes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| victimes.refetch())/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <div class="dis-actions">
                    {l.into_iter().map(|(personne, nom)| view! {
                        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client()
                                        .discipline_protection_fonctionnelle(id, personne)
                                        .await
                                        .map(|_| "Protection fonctionnelle proposée.".to_string())
                                });
                            })>{format!("Proposer la protection fonctionnelle à {nom}")}</Bouton>
                    }).collect_view()}
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn DossierPartageable(id: Uuid) -> impl IntoView {
    let pieces = LocalResource::new(move || async move {
        session::client().discipline_dossier_partageable(id).await
    });
    view! {
        <section aria-labelledby="proc-consultation">
            <h2 id="proc-consultation" class="dis-titre-section">"Pièces consultables par la famille"</h2>
            {move || match pieces.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des pièces du dossier…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pieces.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune pièce jointe aux incidents rattachés."</p>
                }.into_any(),
                Some(Ok(l)) => {
                    let manque = l.iter().any(|x| x.document_partageable_id.is_none());
                    view! {
                        <ul>
                            {l.into_iter().map(|x| {
                                let etat = if x.document_partageable_id.is_some() {
                                    "version occultée prête"
                                } else {
                                    "non partagée : aucune version occultée"
                                };
                                view! { <li>{libelle_piece(&x.nature)}" : "{etat}</li> }
                            }).collect_view()}
                        </ul>
                        {manque.then(|| view! {
                            <Alerte niveau=Niveau::Info titre="Le dépôt d'une version occultée n'est pas encore possible depuis cet écran.".to_string()/>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn AnnulerSanction(id: Uuid, numero: String, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let confirmer = move |_| match motif_recevable(&motif.get()) {
        Ok(m) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_annuler_sanction(id, &m)
                    .await
                    .map(|s| format!("Sanction {} annulée.", s.numero))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(true))>
                {format!("Annuler la sanction {numero}")}
            </Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Annuler la sanction".to_string() id=format!("proc-annuler-{id}")>
            <p>"Pour une erreur matérielle ou une décision du juge. Ses effets cessent et la famille ne la voit plus."</p>
            <ZoneTexte id=format!("proc-annuler-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Annuler la sanction"</Bouton>
            </div>
        </Dialogue>
    }
}
