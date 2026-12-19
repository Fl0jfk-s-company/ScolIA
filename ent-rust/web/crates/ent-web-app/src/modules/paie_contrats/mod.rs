//! Salariés et contrats de paie (socle 49) : `/web/rh/salaries`. La liste des salariés (matricule, NIR et IBAN masqués),
//! leurs contrats, la préparation d'un contrat, l'attestation de signature par la direction et la rémunération de référence.
//! Le serveur reste l'autorité : droits, types et motifs, séparation préparation / signature, journalisation des lectures.

pub mod modele;

use ent_types::paie_rh::{ContratDto, SalarieDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    analyser_date, analyser_euros, corps_preparation, euros, libelle_etat, libelle_type,
    peut_signer, phrase_date, phrase_duree, phrase_periode, phrase_quotite, ton_etat,
    SaisieContrat, MOTIFS_CDD, TYPES_CONTRAT,
};

#[component]
pub fn PageSalaries() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Salariés et contrats"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Salariés et contrats".to_string()
            sous_titre="Les salariés de l'établissement, leurs contrats et leur rémunération de référence.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_lire_salaries_rh() {
            view! { <Salaries/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à la gestion RH et à la paie."/> }.into_any()
        }}
    }
}

/// Le geste en cours sur un contrat.
#[derive(Clone, PartialEq)]
enum Geste {
    Signer(Uuid),
    Remuneration(Uuid),
}

#[component]
fn Salaries() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let salaries = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_salaries().await }
    });
    let employeurs = LocalResource::new(|| async { session::client().rh_employeurs().await });
    let choisi = RwSignal::new(None::<SalarieDto>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="sal-titre">
            <h2 id="sal-titre" class="vs-section-titre">"Salariés"</h2>
            {move || match salaries.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des salariés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun salarié" message="Aucun agent n'est encore enrôlé comme salarié d'un employeur."/> }.into_any(),
                Some(Ok(l)) => {
                    let noms: Vec<(Uuid, String)> = match employeurs.get() {
                        Some(Ok(e)) => e.into_iter().map(|e| (e.id, e.raison_sociale)).collect(),
                        _ => Vec::new(),
                    };
                    view! {
                        <ul class="rhe-liste">
                            {l.into_iter().map(|s| {
                                let employeur = noms.iter().find(|(id, _)| *id == s.employeur_id).map(|(_, n)| n.clone()).unwrap_or_else(|| "Employeur".to_string());
                                let pour_choix = s.clone();
                                let iban = match (&s.iban_masque, s.iban_en_attente) {
                                    (_, true) => "IBAN en attente de validation".to_string(),
                                    (Some(i), false) => format!("IBAN {i}"),
                                    (None, false) => "Pas d'IBAN".to_string(),
                                };
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{format!("Salarié {}", s.matricule)}</strong>
                                        <span>{employeur}</span>
                                        <span class="texte-attenue">{format!("NIR {}", s.nir_masque)}</span>
                                        <span class="texte-attenue">{iban}</span>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(pour_choix.clone())))>"Voir les contrats"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
        {move || choisi.get().map(|s| view! { <Contrats salarie=s version=version ecriture=ecriture/> })}
    }
}

#[component]
fn Contrats(salarie: SalarieDto, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let sid = salarie.id;
    let contrats = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_contrats(sid).await }
    });
    let geste = RwSignal::new(None::<Geste>);
    view! {
        <section class="rhe-section" aria-labelledby="ctr-titre">
            <h2 id="ctr-titre" class="vs-section-titre">{format!("Contrats du salarié {}", salarie.matricule)}</h2>
            {move || moteur.get().peut_preparer_contrats().then(|| view! { <Preparation salarie=sid ecriture=ecriture/> })}
            {move || match contrats.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des contrats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contrats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contrat" message="Ce salarié n'a pas encore de contrat."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|c| ligne_contrat(c, moteur, geste)).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || geste.get().map(|g| match g {
                Geste::Signer(id) => view! { <Signature contrat=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::Remuneration(id) => view! { <Remuneration contrat=id geste=geste version=version ecriture=ecriture/> }.into_any(),
            })}
        </section>
    }
}

fn ligne_contrat(
    c: ContratDto,
    moteur: Signal<crate::noyau::droits_moteur::DroitsMoteur>,
    geste: RwSignal<Option<Geste>>,
) -> impl IntoView {
    let id = c.id;
    let m = moteur.get_untracked();
    let signer = peut_signer(&c, m.peut_signer_contrats());
    let remu = m.peut_lire_remunerations() || m.peut_fixer_remunerations();
    let duree = c.duree_hebdo_minutes.map(phrase_duree);
    let signatures = match (c.signe_salarie_le, c.signe_employeur_le) {
        (Some(s), Some(e)) => Some(format!(
            "Signé par le salarié le {} et par l'employeur le {}",
            phrase_date(s),
            phrase_date(e)
        )),
        _ => None,
    };
    let quotite = if c.quotite_effective_bps == c.quotite_bps {
        format!("Quotité {}", phrase_quotite(c.quotite_bps))
    } else {
        format!(
            "Quotité {} (en vigueur : {})",
            phrase_quotite(c.quotite_bps),
            phrase_quotite(c.quotite_effective_bps)
        )
    };
    view! {
        <li class="rhe-ligne">
            <strong>{libelle_type(&c.type_contrat)}</strong>
            <Badge libelle=libelle_etat(&c.etat) ton=ton_etat(&c.etat)/>
            <span>{phrase_periode(c.du, c.au)}</span>
            <span>{quotite}</span>
            {duree.map(|d| view! { <span>{format!("{d} par semaine")}</span> })}
            {signatures.map(|s| view! { <span class="texte-attenue">{s}</span> })}
            {signer.then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| geste.set(Some(Geste::Signer(id))))>"Attester la signature"</Bouton>
            })}
            {remu.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Remuneration(id))))>"Rémunération"</Bouton>
            })}
        </li>
    }
}

#[component]
fn Preparation(salarie: Uuid, ecriture: Ecriture) -> impl IntoView {
    let type_contrat = RwSignal::new("cdi".to_string());
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let quotite = RwSignal::new("100".to_string());
    let duree = RwSignal::new(String::new());
    let types: Vec<(String, String)> = TYPES_CONTRAT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let motifs: Vec<(String, String)> = MOTIFS_CDD
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let preparer = Callback::new(move |_| {
        let saisie = SaisieContrat {
            type_contrat: type_contrat.get_untracked(),
            motif_cdd: motif.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
            quotite: quotite.get_untracked(),
            duree: duree.get_untracked(),
        };
        ecriture.lancer(async move {
            let corps = corps_preparation(&saisie).map_err(ApiError::Invalide)?;
            session::client().rh_preparer_contrat(salarie, corps).await?;
            Ok("Contrat préparé : il reste à le faire signer, puis la direction atteste la signature.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Préparer un contrat">
            <strong>"Préparer un contrat"</strong>
            <Selection id="ctr-type" libelle="Type de contrat" valeur=type_contrat options=types requis=true/>
            {move || (type_contrat.get() == "cdd").then(|| {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                options.extend(motifs.clone());
                view! { <Selection id="ctr-motif" libelle="Motif du CDD" valeur=motif options=options requis=true/> }
            })}
            <ChampTexte id="ctr-du" libelle="Début du contrat" valeur=du genre="date" requis=true/>
            <ChampTexte id="ctr-au" libelle="Fin du contrat (CDD, alternance)" valeur=au genre="date"/>
            <ChampTexte id="ctr-quotite" libelle="Quotité (en %)" valeur=quotite requis=true/>
            <ChampTexte id="ctr-duree" libelle="Durée hebdomadaire (facultatif, par exemple 17h30)" valeur=duree/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=preparer>"Préparer le contrat"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Signature(contrat: Uuid, geste: RwSignal<Option<Geste>>, ecriture: Ecriture) -> impl IntoView {
    let salarie = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());
    let attester = Callback::new(move |_| {
        let (s, e) = (salarie.get_untracked(), employeur.get_untracked());
        ecriture.lancer(async move {
            let s = analyser_date(&s, "Signature du salarié").map_err(ApiError::Invalide)?;
            let e = analyser_date(&e, "Signature de l'employeur").map_err(ApiError::Invalide)?;
            session::client().rh_signer_contrat(contrat, s, e).await?;
            geste.set(None);
            Ok("Signature attestée : le contrat est signé.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Attester la signature">
            <strong>"Attester la signature du contrat"</strong>
            <p>"La direction atteste les dates de signature des deux parties. Le compte qui a préparé le contrat ne peut pas l'attester."</p>
            <ChampTexte id="sig-salarie" libelle="Signé par le salarié le" valeur=salarie genre="date" requis=true/>
            <ChampTexte id="sig-employeur" libelle="Signé par l'employeur le" valeur=employeur genre="date" requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=attester>"Attester"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Remuneration(
    contrat: Uuid,
    geste: RwSignal<Option<Geste>>,
    version: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let historique = LocalResource::new(move || {
        let _ = version.get();
        async move {
            if moteur.get_untracked().peut_lire_remunerations() {
                session::client().rh_remunerations(contrat).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let du = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let fixer = Callback::new(move |_| {
        let (d, m) = (du.get_untracked(), montant.get_untracked());
        ecriture.lancer(async move {
            let d = analyser_date(&d, "Date d'effet").map_err(ApiError::Invalide)?;
            let c = analyser_euros(&m).map_err(ApiError::Invalide)?;
            session::client()
                .rh_fixer_remuneration(contrat, d, c)
                .await?;
            du.set(String::new());
            montant.set(String::new());
            Ok("Rémunération enregistrée.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Rémunération de référence">
            <strong>"Rémunération de référence"</strong>
            {move || match historique.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la rémunération…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Vous n'avez pas le droit de lire la rémunération."</p> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune rémunération" message="Aucune rémunération n'est encore fixée pour ce contrat."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <p class="texte-attenue">"Cette lecture est journalisée."</p>
                    <ul class="rhe-liste">
                        {l.into_iter().map(|r| view! {
                            <li class="rhe-ligne">
                                <strong>{format!("{} par mois", euros(r.salaire_base_mensuel_centimes))}</strong>
                                <span>{phrase_periode(r.du, r.au)}</span>
                                {r.taux_horaire_centimes.map(|t| view! { <span class="texte-attenue">{format!("Taux horaire {}", euros(t))}</span> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().peut_fixer_remunerations().then(|| view! {
                <ChampTexte id="remu-du" libelle="Nouvelle rémunération à partir du" valeur=du genre="date" requis=true/>
                <ChampTexte id="remu-montant" libelle="Salaire de base mensuel brut (en euros)" valeur=montant requis=true/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=fixer>"Enregistrer"</Bouton>
                </div>
            })}
            <div class="rhe-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}
