//! Salariés et contrats de paie (socle 49) : `/web/rh/salaries`. La liste des salariés (matricule, NIR et IBAN masqués),
//! leurs contrats, la préparation d'un contrat, l'attestation de signature par la direction et la rémunération de référence.
//! Le serveur reste l'autorité : droits, types et motifs, séparation préparation / signature, journalisation des lectures.

mod documents;
pub mod dossier_paie;
mod employeur;
pub(crate) mod fichiers;
pub mod modele;
mod pieces_attendues;
mod profil;
mod solde;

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
    analyser_date, analyser_euros, contrat_vivant, controler_enrolement, controler_fin,
    controler_piece, corps_avenant, corps_preparation, documents_rattachables, euros, libelle_etat,
    libelle_objet, libelle_piece, libelle_type, peut_annuler_contrat, peut_renouveler_essai,
    peut_signer, phrase_completude, phrase_date, phrase_duree, phrase_periode, phrase_quotite,
    ton_etat, SaisieAvenant, SaisieContrat, MOTIFS_CDD, MOTIFS_FIN, NATURES_PIECE, OBJETS_AVENANT,
    TYPES_CONTRAT,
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
        {move || {
            let m = moteur.get();
            let personnel = droits.get().personnel;
            let salaries = personnel && m.peut_lire_salaries_rh();
            let pieces = personnel && m.peut_parametrer_paie();
            if salaries || pieces {
                view! {
                    {salaries.then(|| view! { <Salaries/> })}
                    {pieces.then(|| view! { <employeur::Employeurs/> })}
                    {pieces.then(|| view! { <pieces_attendues::PiecesAttendues/> })}
                }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à la gestion RH et à la paie."/> }.into_any()
            }
        }}
    }
}

/// Le geste en cours sur un contrat.
#[derive(Clone, PartialEq)]
enum Geste {
    Signer(Uuid),
    Remuneration(Uuid),
    Avenant(Uuid),
    SignerAvenant(Uuid),
    Fin(Uuid),
    Essai(Uuid),
    Annuler(Uuid),
    Profil(Uuid),
    Solde(Uuid),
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
    // Les noms viennent de l'annuaire du personnel ; sans ce droit, le matricule seul est affiché.
    let annuaire = LocalResource::new(|| async {
        session::client()
            .annuaire_personnel("", "actif,prevu,suspendu,parti")
            .await
    });
    let choisi = RwSignal::new(None::<SalarieDto>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || use_droits_moteur().get().peut_gerer_dossiers_rh().then(|| view! {
            <Enrolement salaries=salaries employeurs=employeurs annuaire=annuaire ecriture=ecriture/>
        })}
        <section class="rhe-section" aria-labelledby="sal-titre">
            <h2 id="sal-titre" class="vs-section-titre">"Salariés"</h2>
            {move || match salaries.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des salariés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun salarié" message="Aucun agent n'est encore enrôlé comme salarié d'un employeur."/> }.into_any(),
                Some(Ok(l)) => {
                    let agents: Vec<(Uuid, String)> = match annuaire.get() {
                        Some(Ok(a)) => a.into_iter().map(|a| (a.agent_id, a.nom_affiche)).collect(),
                        _ => Vec::new(),
                    };
                    let noms: Vec<(Uuid, String)> = match employeurs.get() {
                        Some(Ok(e)) => e.into_iter().map(|e| (e.id, e.raison_sociale)).collect(),
                        _ => Vec::new(),
                    };
                    view! {
                        <ul class="rhe-liste">
                            {l.into_iter().map(|s| {
                                let employeur = noms.iter().find(|(id, _)| *id == s.employeur_id).map(|(_, n)| n.clone()).unwrap_or_else(|| "Employeur".to_string());
                                let pour_choix = s.clone();
                                let nom = agents.iter().find(|(id, _)| *id == s.agent_id).map(|(_, n)| n.clone()).or_else(|| s.nom.clone());
                                let iban = match (&s.iban_masque, s.iban_en_attente) {
                                    (_, true) => "IBAN en attente de validation".to_string(),
                                    (Some(i), false) => format!("IBAN {i}"),
                                    (None, false) => "Pas d'IBAN".to_string(),
                                };
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{match nom { Some(n) => format!("{n} (matricule {})", s.matricule), None => format!("Salarié {}", s.matricule) }}</strong>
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
            {move || moteur.get().peut_lire_salaries_rh().then(|| view! { <Dossier salarie=sid version=version ecriture=ecriture/> })}
            {move || moteur.get().peut_preparer_contrats().then(|| view! { <Preparation salarie=sid ecriture=ecriture/> })}
            {move || {
                let m = moteur.get();
                let annuler = m.peut_calculer_paie();
                m.peut_lire_calculs_paie().then(|| view! {
                    <solde::Soldes salarie=sid version=version annuler=annuler ecriture=ecriture/>
                    {annuler.then(|| view! {
                        <p><a href=ent_web_api::lien_archive_du_salarie(sid) target="_blank" rel="external noopener noreferrer">"Archive de tous ses bulletins, à lui remettre à son départ (nouvel onglet)"</a></p>
                    })}
                })
            }}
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
                Geste::Avenant(id) => view! { <Avenant contrat=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::SignerAvenant(id) => view! { <SignatureAvenant avenant=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::Essai(id) => view! { <Essai contrat=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::Annuler(id) => view! { <Annulation contrat=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::Fin(id) => view! { <Fin contrat=id geste=geste ecriture=ecriture/> }.into_any(),
                Geste::Profil(id) => view! { <profil::Profil contrat=id geste=geste version=version ecriture=ecriture/> }.into_any(),
                Geste::Solde(id) => view! { <solde::Solde contrat=id geste=geste ecriture=ecriture/> }.into_any(),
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
    let vivant = contrat_vivant(&c);
    let avenant = vivant && m.peut_preparer_contrats();
    let terminer = vivant && m.peut_gerer_dossiers_rh();
    let signer_avenants = m.peut_signer_contrats();
    let essai = peut_renouveler_essai(&c) && m.peut_gerer_dossiers_rh();
    let annuler = peut_annuler_contrat(&c) && m.peut_preparer_contrats();
    let avenants = c.avenants.clone();
    let signe = matches!(c.etat.as_str(), "signe" | "en_cours" | "rompu" | "termine");
    let cotisation = signe && m.peut_calculer_paie();
    let solde = signe && (c.au.is_some() || c.fin_le.is_some()) && m.peut_calculer_paie();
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
            {cotisation.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Profil(id))))>"Profil de cotisation"</Bouton>
            })}
            {solde.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Solde(id))))>"Solde de tout compte"</Bouton>
            })}
            {avenant.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Avenant(id))))>"Préparer un avenant"</Bouton>
            })}
            {essai.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::Essai(id))))>"Renouveler l'essai"</Bouton>
            })}
            {annuler.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Annuler(id))))>"Annuler le contrat"</Bouton>
            })}
            {terminer.then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(Some(Geste::Fin(id))))>"Mettre fin au contrat"</Bouton>
            })}
            {(!avenants.is_empty()).then(|| view! {
                <ul class="rhe-liste">
                    {avenants.into_iter().map(|a| {
                        let aid = a.id;
                        let etat = match a.signe_le {
                            Some(d) => format!("signé le {}", phrase_date(d)),
                            None => "à signer".to_string(),
                        };
                        let detail = match (a.nouvelle_quotite_bps, a.nouveau_terme) {
                            (Some(q), _) => format!(" — nouvelle quotité {}", phrase_quotite(q)),
                            (_, Some(t)) => format!(" — nouveau terme {}", phrase_date(t)),
                            _ => String::new(),
                        };
                        let signable = signer_avenants && a.signe_le.is_none();
                        view! {
                            <li class="rhe-ligne">
                                <span>{format!("Avenant {} au {}, {etat}{detail}", libelle_objet(&a.objet).to_lowercase(), phrase_date(a.effet_le))}</span>
                                {signable.then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| geste.set(Some(Geste::SignerAvenant(aid))))>"Attester la signature de l'avenant"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
        </li>
    }
}

#[component]
fn Preparation(salarie: Uuid, ecriture: Ecriture) -> impl IntoView {
    let type_contrat = RwSignal::new("cdi".to_string());
    let motif = RwSignal::new(String::new());
    let remplace = RwSignal::new(String::new());
    let collegues = LocalResource::new(|| async { session::client().rh_salaries().await });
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
            remplace: remplace.get_untracked(),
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
            {move || (type_contrat.get() == "cdd" && motif.get() == "remplacement").then(|| {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                if let Some(Ok(l)) = collegues.get() {
                    options.extend(l.into_iter().filter(|c| c.id != salarie).map(|c| (c.id.to_string(), c.nom.clone().map_or_else(|| format!("Salarié {}", c.matricule), |n| format!("{n} (matricule {})", c.matricule)))));
                }
                view! { <Selection id="ctr-remplace" libelle="Salarié remplacé" valeur=remplace options=options requis=true/> }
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

#[component]
fn Enrolement(
    salaries: LocalResource<Result<Vec<SalarieDto>, ApiError>>,
    employeurs: LocalResource<Result<Vec<ent_types::paie_rh::EmployeurDto>, ApiError>>,
    annuaire: LocalResource<Result<Vec<ent_types::personnels::AgentResumeDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());
    let matricule = RwSignal::new(String::new());
    let nir = RwSignal::new(String::new());
    let enroler = Callback::new(move |_| {
        let (a, e, m, n) = (
            agent.get_untracked(),
            employeur.get_untracked(),
            matricule.get_untracked(),
            nir.get_untracked(),
        );
        ecriture.lancer(async move {
            let (a, e, m, n) = controler_enrolement(&a, &e, &m, &n).map_err(ApiError::Invalide)?;
            session::client().rh_enroler_salarie(a, e, &m, &n).await?;
            nir.set(String::new());
            matricule.set(String::new());
            Ok("Salarié enrôlé : le numéro de sécurité sociale est scellé, seul un masque s'affiche.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Enrôler un salarié">
            <strong>"Enrôler un salarié"</strong>
            {move || {
                let deja: Vec<Uuid> = match salaries.get() {
                    Some(Ok(l)) => l.iter().map(|s| s.agent_id).collect(),
                    _ => Vec::new(),
                };
                let mut agents = vec![(String::new(), "Choisir…".to_string())];
                if let Some(Ok(a)) = annuaire.get() {
                    agents.extend(a.into_iter().filter(|a| !deja.contains(&a.agent_id)).map(|a| (a.agent_id.to_string(), a.nom_affiche)));
                }
                let mut emps = vec![(String::new(), "Choisir…".to_string())];
                if let Some(Ok(e)) = employeurs.get() {
                    emps.extend(e.into_iter().map(|e| (e.id.to_string(), e.raison_sociale)));
                }
                view! {
                    <Selection id="enr-agent" libelle="Agent du personnel" valeur=agent options=agents requis=true/>
                    <Selection id="enr-employeur" libelle="Employeur" valeur=employeur options=emps requis=true/>
                }
            }}
            <ChampTexte id="enr-matricule" libelle="Matricule" valeur=matricule requis=true/>
            <ChampTexte id="enr-nir" libelle="Numéro de sécurité sociale (15 caractères, jamais réaffiché)" valeur=nir genre="password" autocomplete="off" requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enroler>"Enrôler"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Avenant(contrat: Uuid, geste: RwSignal<Option<Geste>>, ecriture: Ecriture) -> impl IntoView {
    let effet = RwSignal::new(String::new());
    let objet = RwSignal::new("quotite".to_string());
    let quotite = RwSignal::new(String::new());
    let terme = RwSignal::new(String::new());
    let objets: Vec<(String, String)> = OBJETS_AVENANT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let preparer = Callback::new(move |_| {
        let saisie = SaisieAvenant {
            effet_le: effet.get_untracked(),
            objet: objet.get_untracked(),
            quotite: quotite.get_untracked(),
            nouveau_terme: terme.get_untracked(),
        };
        ecriture.lancer(async move {
            let corps = corps_avenant(&saisie).map_err(ApiError::Invalide)?;
            session::client().rh_preparer_avenant(contrat, corps).await?;
            geste.set(None);
            Ok("Avenant préparé : il reste à le faire signer, puis la direction atteste la signature.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Préparer un avenant">
            <strong>"Préparer un avenant"</strong>
            <Selection id="av-objet" libelle="Objet" valeur=objet options=objets requis=true/>
            <ChampTexte id="av-effet" libelle="Date d'effet" valeur=effet genre="date" requis=true/>
            {move || (objet.get() == "quotite").then(|| view! {
                <ChampTexte id="av-quotite" libelle="Nouvelle quotité (en %)" valeur=quotite requis=true/>
            })}
            {move || (objet.get() == "duree").then(|| view! {
                <ChampTexte id="av-terme" libelle="Nouveau terme" valeur=terme genre="date" requis=true/>
            })}
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=preparer>"Préparer l'avenant"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn SignatureAvenant(
    avenant: Uuid,
    geste: RwSignal<Option<Geste>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let attester = Callback::new(move |_| {
        let d = date.get_untracked();
        ecriture.lancer(async move {
            let d = analyser_date(&d, "Date de signature").map_err(ApiError::Invalide)?;
            session::client().rh_signer_avenant(avenant, d).await?;
            geste.set(None);
            Ok("Signature de l'avenant attestée.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Attester la signature de l'avenant">
            <strong>"Attester la signature de l'avenant"</strong>
            <ChampTexte id="sav-date" libelle="Signé le" valeur=date genre="date" requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=attester>"Attester"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Fin(contrat: Uuid, geste: RwSignal<Option<Geste>>, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let mut motifs = vec![(String::new(), "Choisir…".to_string())];
    motifs.extend(
        MOTIFS_FIN
            .iter()
            .map(|(c, l)| (c.to_string(), l.to_string())),
    );
    let terminer = Callback::new(move |_| {
        let (d, m) = (date.get_untracked(), motif.get_untracked());
        ecriture.lancer(async move {
            let fin = controler_fin(&d, &m).map_err(ApiError::Invalide)?;
            session::client()
                .rh_terminer_contrat(contrat, fin, &m)
                .await?;
            geste.set(None);
            Ok("Fin de contrat enregistrée.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Mettre fin au contrat">
            <strong>"Mettre fin au contrat"</strong>
            <p>"La date et le motif alimentent les échéances, le solde de tout compte et la DSN. Vérifiez-les avant de confirmer."</p>
            <ChampTexte id="fin-date" libelle="Date de fin" valeur=date genre="date" requis=true/>
            <Selection id="fin-motif" libelle="Motif" valeur=motif options=motifs requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=terminer>"Confirmer la fin du contrat"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Essai(contrat: Uuid, geste: RwSignal<Option<Geste>>, ecriture: Ecriture) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let renouveler = Callback::new(move |_| {
        let f = fin.get_untracked();
        ecriture.lancer(async move {
            let f = analyser_date(&f, "Nouvelle fin d'essai").map_err(ApiError::Invalide)?;
            session::client().rh_renouveler_essai(contrat, f).await?;
            geste.set(None);
            Ok("Période d'essai renouvelée.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Renouveler l'essai">
            <strong>"Renouveler la période d'essai"</strong>
            <p>"Le serveur vérifie que le renouvellement est permis (contrat signé, essai en cours, durée maximale)."</p>
            <ChampTexte id="essai-fin" libelle="Nouvelle fin de période d'essai" valeur=fin genre="date" requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=renouveler>"Renouveler"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Annulation(contrat: Uuid, geste: RwSignal<Option<Geste>>, ecriture: Ecriture) -> impl IntoView {
    let annuler = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().rh_annuler_contrat(contrat).await?;
            geste.set(None);
            Ok("Contrat annulé.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Annuler le contrat">
            <strong>"Annuler ce contrat ?"</strong>
            <p>"Seul un contrat encore à signer s'annule. Un contrat signé se termine par une fin de contrat."</p>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=annuler>"Annuler le contrat"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

/// Dossier d'embauche : complétude, pièces actives, retrait, rattachement d'un document RH choisi dans la liste et
/// téléversement d'un nouveau fichier.
#[component]
fn Dossier(salarie: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let dossier = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_dossier(salarie).await }
    });
    let documents = LocalResource::new(move || {
        let _ = version.get();
        // La liste ne sert qu'au rattachement : qui ne fait que lire le dossier ne la demande pas (la lecture est
        // journalisée par le serveur).
        let gerer = moteur.get().peut_gerer_dossiers_rh();
        async move {
            if gerer {
                session::client().rh_documents_agent(salarie).await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let nature = RwSignal::new(String::new());
    let document = RwSignal::new(String::new());
    let valide_du = RwSignal::new(String::new());
    let expire_le = RwSignal::new(String::new());
    let natures: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            NATURES_PIECE
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string())),
        )
        .collect();
    let deposer = Callback::new(move |_| {
        let (n, d, v, e) = (
            nature.get_untracked(),
            document.get_untracked(),
            valide_du.get_untracked(),
            expire_le.get_untracked(),
        );
        ecriture.lancer(async move {
            let (doc, v, e) = controler_piece(&n, &d, &v, &e).map_err(ApiError::Invalide)?;
            session::client().rh_deposer_piece(salarie, &n, doc, v, e).await?;
            document.set(String::new());
            Ok("Pièce rattachée au dossier ; une ancienne pièce de même nature est retirée (tracée).".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Dossier d'embauche">
            <strong>"Dossier d'embauche"</strong>
            {move || match dossier.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du dossier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
                Some(Ok(d)) => {
                    let gerer = moteur.get_untracked().peut_gerer_dossiers_rh();
                    let ton = if d.complet { ent_web_ui::TonEtat::Ok } else { ent_web_ui::TonEtat::Avertissement };
                    view! {
                        <p><Badge libelle=if d.complet { "Complet" } else { "À compléter" } ton=ton/>" "{phrase_completude(&d.manquantes, &d.expirees, d.complet)}</p>
                        <p class="texte-attenue">"La lecture du dossier est journalisée."</p>
                        <ul class="rhe-liste">
                            {d.pieces.into_iter().map(|p| {
                                let pid = p.id;
                                let validite = match (p.valide_du, p.expire_le) {
                                    (Some(a), Some(b)) => format!("valable du {} au {}", phrase_date(a), phrase_date(b)),
                                    (None, Some(b)) => format!("expire le {}", phrase_date(b)),
                                    (Some(a), None) => format!("valable depuis le {}", phrase_date(a)),
                                    (None, None) => "sans échéance".to_string(),
                                };
                                view! {
                                    <li class="rhe-ligne">
                                        <strong>{libelle_piece(&p.nature_piece)}</strong>
                                        <span class="texte-attenue">{validite}</span>
                                        {gerer.then(|| view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rh_retirer_piece(salarie, pid).await?;
                                                    Ok("Pièce retirée du dossier (la trace est conservée).".to_string())
                                                });
                                            })>"Retirer"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || moteur.get().peut_gerer_dossiers_rh().then(|| view! {
                <Selection id="piece-nature" libelle="Nature de la pièce à rattacher" valeur=nature options=natures.clone() requis=true/>
                {move || match documents.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des documents RH…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| documents.refetch())/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <Selection
                            id="piece-doc"
                            libelle="Document RH de l'agent à rattacher"
                            valeur=document
                            options=documents_rattachables(&l)
                            aide="Absent de la liste ? Téléversez d'abord le fichier ci-dessous."
                            requis=true
                        />
                    }.into_any(),
                }}
                <ChampTexte id="piece-du" libelle="Valable à partir du (facultatif)" valeur=valide_du genre="date"/>
                <ChampTexte id="piece-fin" libelle="Expire le (facultatif)" valeur=expire_le genre="date"/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=deposer>"Rattacher la pièce"</Bouton>
                </div>
            })}
            {move || moteur.get().peut_gerer_dossiers_rh().then(|| view! { <documents::Televersement salarie=salarie ecriture=ecriture/> })}
        </section>
    }
}
