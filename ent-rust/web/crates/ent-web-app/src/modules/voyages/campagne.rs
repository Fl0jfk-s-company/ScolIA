//! Campagne d'autorisations : fermeture, attestation papier en masse (séjour repris) et désaccord déclaré par le
//! secrétariat. Aucune règle ici : le serveur décide (droits, état de la campagne, séjour repris, qualité du
//! signataire, refus en ligne) et son refus est affiché tel quel. Chaque geste qui engage demande confirmation.

use ent_types::voyages::{MatriceExigencesDto, SignatairesParticipantDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Dialogue, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_campagne::{
    composer_attestation, composer_desaccord, nombre_coches, phrase_attestation,
    AttestationPreparee, LigneAttestation, CONFIRMATION_CLORE, CONFIRMATION_DESACCORD,
};
use super::modele_guichet::{libelle_eleve, libelle_signataire};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Gestion de la campagne ouverte (secrétariat, direction : droit de gérer les participants).
#[component]
pub fn PanneauCampagne(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let matrice =
        LocalResource::new(move || async move { session::client().voyage_exigences(id).await });
    let signataires =
        LocalResource::new(move || async move { session::client().voyage_signataires(id).await });
    view! {
        {move || match (matrice.get(), signataires.get()) {
            (Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))), _) => ().into_any(),
            (Some(Err(e)), _) | (_, Some(Err(e))) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { matrice.refetch(); signataires.refetch(); })/>
            }.into_any(),
            (Some(Ok(m)), Some(Ok(s))) => contenu(id, m, s, ecriture).into_any(),
            _ => view! { <Squelette lignes=2 libelle="Chargement de la campagne…"/> }.into_any(),
        }}
    }
}

fn contenu(
    id: Uuid,
    m: MatriceExigencesDto,
    s: Vec<SignatairesParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let Some(c) = m.campagne.clone() else {
        return ().into_any();
    };
    if c.statut != "ouverte" {
        return view! {
            <section aria-labelledby="voy-campagne">
                <h2 id="voy-campagne" class="vs-section-titre">"Campagne d'autorisations"</h2>
                <Alerte niveau=Niveau::Info titre="La campagne est close : plus aucun coupon ni décision en ligne n'est accepté.".to_string()/>
            </section>
        }
        .into_any();
    }
    view! {
        <section aria-labelledby="voy-campagne">
            <h2 id="voy-campagne" class="vs-section-titre">"Campagne d'autorisations"</h2>
            <Cloture id=id ecriture=ecriture/>
            {m.reprise.then(|| view! { <Attestation id=id s=s.clone() ecriture=ecriture/> })}
            <Desaccord id=id s=s ecriture=ecriture/>
        </section>
    }
    .into_any()
}

#[component]
fn Cloture(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div class="voy-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ouvert.set(true))>"Clore la campagne…"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Clore la campagne d'autorisations" id="voy-clore-dialogue">
            <p>{CONFIRMATION_CLORE}</p>
            <div class="voy-actions">
                <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        ouvert.set(false);
                        ecriture.lancer(async move {
                            session::client().voyage_campagne_clore(id).await?;
                            Ok("Campagne close.".to_string())
                        })
                    })>"Confirmer la clôture"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Une ligne : une case, un signataire (le premier proposé par défaut).
#[derive(Clone, Copy)]
struct ChampsLigne {
    coche: RwSignal<bool>,
    signataire: RwSignal<String>,
}

#[component]
fn Attestation(id: Uuid, s: Vec<SignatairesParticipantDto>, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let preparee = RwSignal::new(None::<AttestationPreparee>);
    let champs: Vec<(SignatairesParticipantDto, ChampsLigne)> = s
        .into_iter()
        .map(|p| {
            let premier = p
                .signataires
                .first()
                .map(|x| x.personne_id.to_string())
                .unwrap_or_default();
            let c = ChampsLigne {
                coche: RwSignal::new(false),
                signataire: RwSignal::new(premier),
            };
            (p, c)
        })
        .collect();
    let lecture: Vec<(Uuid, ChampsLigne)> =
        champs.iter().map(|(p, c)| (p.participant_id, *c)).collect();
    let lecture = StoredValue::new(lecture);
    let lire = move || -> Vec<LigneAttestation> {
        lecture.with_value(|v| {
            v.iter()
                .map(|(p, c)| LigneAttestation {
                    participant: *p,
                    coche: c.coche.get(),
                    signataire: c.signataire.get(),
                })
                .collect()
        })
    };
    let nb = Memo::new(move |_| nombre_coches(&lire()));
    view! {
        <details class="voy-details">
            <summary>"Attestation de coupons papier en masse (séjour repris de l'ancien ENT)"</summary>
            <p class="voy-note">"Réservée aux séjours repris : le serveur refuse tout autre cas. L'attestation n'est jamais présumée et ne remplace pas un scan pour un refus donné en ligne."</p>
            {if champs.is_empty() {
                view! { <p class="texte-attenue">"Aucun élève inscrit."</p> }.into_any()
            } else {
                view! {
                    <fieldset class="voy-fieldset">
                        <legend>"Élèves dont le coupon papier est reçu"</legend>
                        {champs.into_iter().map(|(p, c)| {
                            let cid = format!("voy-att-{}", p.participant_id);
                            let sid = format!("voy-att-s-{}", p.participant_id);
                            let options: Vec<(String, String)> = p.signataires.iter()
                                .map(|x| (x.personne_id.to_string(), libelle_signataire(x))).collect();
                            view! {
                                <div class="voy-ligne">
                                    <Case id=cid libelle=libelle_eleve(&p) coche=c.coche/>
                                    <Selection id=sid libelle="Signataire" valeur=c.signataire options=options/>
                                </div>
                            }
                        }).collect_view()}
                    </fieldset>
                }.into_any()
            }}
            <ChampTexte id="voy-att-date" libelle="Date portée par les coupons" valeur=date genre="date" requis=true
                aide="La date écrite sur les coupons, pas celle d'aujourd'hui."/>
            <p class="texte-attenue" aria-live="polite">{move || format!("{} élève(s) coché(s)", nb.get())}</p>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        match composer_attestation(&lire(), &date.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(p) => { erreur.set(None); preparee.set(Some(p)); ouvert.set(true); }
                        }
                    })>"Relire et attester…"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Confirmer l'attestation" id="voy-att-dialogue">
                <p>{move || preparee.get().map(|p| phrase_attestation(&p)).unwrap_or_default()}</p>
                <div class="voy-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let Some(p) = preparee.get_untracked() else { return };
                            ouvert.set(false);
                            ecriture.lancer(async move {
                                session::client().voyage_attestations_papier(id, &p.lignes, p.signee_le, true).await?;
                                Ok("Attestation enregistrée.".to_string())
                            })
                        })>"Je confirme l'attestation"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </Dialogue>
        </details>
    }
}

#[component]
fn Desaccord(id: Uuid, s: Vec<SignatairesParticipantDto>, ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(String::new());
    let titulaire = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ouvert = RwSignal::new(false);
    let choix = RwSignal::new(None::<(Uuid, Uuid)>);
    let options_eleve: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir l'élève…".to_string()))
            .chain(
                s.iter()
                    .map(|p| (p.participant_id.to_string(), libelle_eleve(p))),
            )
            .collect();
    let pour_titulaires = StoredValue::new(s);
    // Changer d'élève efface le titulaire choisi : il n'est valable que pour cet élève.
    Effect::new(move |_| {
        eleve.track();
        titulaire.set(String::new());
    });
    let options_titulaire = move || {
        let choisi = eleve.get();
        let mut o = vec![(String::new(), "Choisir le titulaire…".to_string())];
        pour_titulaires.with_value(|v| {
            if let Some(p) = v.iter().find(|p| p.participant_id.to_string() == choisi) {
                o.extend(
                    p.signataires
                        .iter()
                        .map(|x| (x.personne_id.to_string(), libelle_signataire(x))),
                );
            }
        });
        o
    };
    view! {
        <details class="voy-details">
            <summary>"Déclarer un désaccord des responsables"</summary>
            <p class="voy-note">"À utiliser quand un titulaire de l'autorité parentale s'oppose au départ de l'élève. L'élève est bloqué jusqu'à la décision motivée de la direction."</p>
            <Selection id="voy-des-eleve" libelle="Élève" valeur=eleve options=options_eleve requis=true/>
            {move || view! {
                <Selection id="voy-des-titulaire" libelle="Titulaire en désaccord" valeur=titulaire options=options_titulaire() requis=true/>
            }}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <div class="voy-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| {
                        match composer_desaccord(&eleve.get_untracked(), &titulaire.get_untracked()) {
                            Err(m) => erreur.set(Some(m)),
                            Ok(c) => { erreur.set(None); choix.set(Some(c)); ouvert.set(true); }
                        }
                    })>"Déclarer le désaccord…"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre="Confirmer le désaccord" id="voy-des-dialogue">
                <p>{CONFIRMATION_DESACCORD}</p>
                <div class="voy-actions">
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| {
                            let Some((p, t)) = choix.get_untracked() else { return };
                            ouvert.set(false);
                            ecriture.lancer(async move {
                                session::client().voyage_desaccord_declarer(id, p, t).await?;
                                Ok("Désaccord déclaré : l'élève est en suspens.".to_string())
                            })
                        })>"Confirmer le blocage"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </Dialogue>
        </details>
    }
}
