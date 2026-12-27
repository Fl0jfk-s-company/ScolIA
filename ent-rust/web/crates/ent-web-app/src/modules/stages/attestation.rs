//! Fin de stage (socle 39, lot ST5) : attestation (établissement, tuteur, famille), contestation des jours, évaluation
//! de l'accueil par l'élève, et le tableau des semaines par classe. Le serveur décide de tous les droits.

use chrono::NaiveDate;
use ent_types::stages::SignerLienBody;
use ent_types::stages_attestation::*;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::fichier::lire_scan;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_en_phrase;

const FICHIER: &str = "attestation-de-stage.pdf";

/// Des dixièmes de semaine en texte : 45 donne « 4,5 ».
fn semaines(d: u32) -> String {
    format!("{},{}", d / 10, d % 10)
}

/// Des dates « 09/12/2026, 10/12/2026 » (ou au format AAAA-MM-JJ) ; `None` si l'une n'est pas lisible.
fn lire_jours(texte: &str) -> Option<Vec<NaiveDate>> {
    texte
        .split([',', ';', ' ', '\n'])
        .filter(|s| !s.is_empty())
        .map(|s| {
            NaiveDate::parse_from_str(s, "%d/%m/%Y")
                .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
                .ok()
        })
        .collect()
}

fn jours_fr(j: &[NaiveDate]) -> String {
    j.iter()
        .map(|d| d.format("%d/%m/%Y").to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn resume(a: &AttestationStageDto) -> String {
    let absences = if a.jours_absents.is_empty() {
        "aucune absence".to_string()
    } else {
        format!("absences : {}", jours_fr(&a.jours_absents))
    };
    format!(
        "{} jours de présence sur {} ({} semaines), {absences}.",
        a.jours_effectifs,
        a.jours_prevus,
        semaines(a.semaines_dixiemes)
    )
}

fn etat_badge(etat: &str) -> impl IntoView + use<> {
    let (libelle, ton) = match etat {
        "signee" => ("Signée par l'organisme", TonEtat::Ok),
        "papier_recu" => ("Document reçu, à contrôler", TonEtat::Neutre),
        _ => ("En attente de signature", TonEtat::Neutre),
    };
    view! { <Badge libelle=libelle.to_string() ton=ton/> }
}

// ───────────────────────── Établissement ─────────────────────────

/// Dans la fiche de suivi d'un stagiaire.
#[component]
pub fn SectionAttestation(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().stages_attestation(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-attestation">
            <h2 id="stg-h-attestation">"Attestation de stage"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'attestation…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Dossier id=id d=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Dossier(id: Uuid, d: DossierAttestationDto, ecriture: Ecriture) -> impl IntoView {
    let peut = d.peut_preparer;
    let existe = d.attestation.is_some();
    let absents = RwSignal::new(
        d.attestation
            .as_ref()
            .map(|a| jours_fr(&a.jours_absents))
            .unwrap_or_default(),
    );
    let motif = RwSignal::new(String::new());
    let preparer = move |_| {
        // À la première préparation, les absences viennent des signalements du tuteur.
        let jours = if existe {
            lire_jours(&absents.get_untracked()).map(Some)
        } else {
            Some(None)
        };
        let b = jours.map(|jours_absents| PreparerAttestationBody {
            jours_absents,
            activites: None,
            motif_correction: existe.then(|| motif.get_untracked()),
        });
        ecriture.lancer(async move {
            let b = b.ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Une date n'est pas lisible.".into())
            })?;
            session::client()
                .stages_preparer_attestation(id, &b)
                .await?;
            Ok("Attestation préparée. Le tuteur est invité à la signer.".to_string())
        });
    };
    let telecharger = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().stages_attestation_pdf(id).await?;
            enregistrer_telechargement(FICHIER, "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Attestation téléchargée.".to_string())
        });
    };
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let papier = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let fichier_base64 = lire_scan(input)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            session::client()
                .stages_papier_attestation(id, &PapierAttestationBody { fichier_base64 })
                .await?;
            Ok("Signature papier enregistrée.".to_string())
        });
    };
    view! {
        {match d.attestation.clone() {
            None => view! { <p class="texte-attenue">"Aucune attestation préparée."</p> }.into_any(),
            Some(a) => view! {
                <p>{etat_badge(&a.etat)}" "{resume(&a)}</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Télécharger"</Bouton>
                {(peut && a.etat == "a_signer").then(|| view! {
                    <p>
                        <label for="stg-scan-attestation">"Attestation signée sur papier (PDF, JPEG ou PNG)"</label>" "
                        <input type="file" id="stg-scan-attestation" accept="application/pdf,image/jpeg,image/png" node_ref=champ/>
                    </p>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(papier)>
                        "Enregistrer la signature papier"
                    </Bouton>
                })}
            }.into_any(),
        }}
        {d.contestations.into_iter().map(|c| view! { <Contestation id=id c=c peut=peut ecriture=ecriture/> }).collect_view()}
        {peut.then(|| view! {
            {existe.then(|| view! {
                <ChampTexte id="stg-att-absents" libelle="Jours d'absence corrigés (JJ/MM/AAAA, séparés par des virgules)" valeur=absents/>
                <ChampTexte id="stg-att-motif" libelle="Pourquoi remplacer l'attestation" valeur=motif/>
            })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(preparer)>
                {if existe { "Remplacer l'attestation" } else { "Préparer l'attestation" }}
            </Bouton>
        })}
    }
}

#[component]
fn Contestation(
    id: Uuid,
    c: ContestationStageDto,
    peut: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let cid = c.id;
    let ouverte = c.etat == "ouverte";
    let reponse = RwSignal::new(String::new());
    let repondre = move |acceptee: bool| {
        ecriture.lancer(async move {
            session::client()
                .stages_traiter_contestation(
                    id,
                    cid,
                    &TraiterContestationBody {
                        acceptee,
                        reponse: reponse.get_untracked(),
                    },
                )
                .await?;
            Ok(if acceptee {
                "Contestation acceptée : remplacez maintenant l'attestation.".to_string()
            } else {
                "Réponse enregistrée.".to_string()
            })
        });
    };
    view! {
        <div class="stg-carte">
            <strong>"Contestation"</strong>
            <p>{format!("{} {}", c.motif, jours_fr(&c.jours))}</p>
            {c.reponse.clone().map(|r| view! { <p class="texte-attenue">{format!("Réponse : {r}")}</p> })}
            {(ouverte && peut).then(|| view! {
                <ChampTexte id=format!("stg-rep-{cid}") libelle="Réponse" valeur=reponse/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(true))>"Accepter"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| repondre(false))>
                    "Rejeter"
                </Bouton>
            })}
        </div>
    }
}

// ───────────────────────── Tuteur (lien public) ─────────────────────────

#[component]
pub fn TuteurAttestation(
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        session::client_public()
            .stages_lien_attestation(&jeton.get_value(), etab.get_value())
            .await
    });
    let defi = RwSignal::new(None::<(Uuid, String)>);
    let code = RwSignal::new(String::new());
    let demander = move |_| {
        ecriture.lancer(async move {
            let c = session::client_public()
                .stages_lien_attestation_code(&jeton.get_value(), etab.get_value())
                .await?;
            defi.set(Some((c.defi_id, c.contact.clone())));
            Ok(format!("Code envoyé à {}.", c.contact))
        });
    };
    let signer = move |_| {
        let Some((defi_id, _)) = defi.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client_public()
                .stages_lien_attestation_signer(
                    &jeton.get_value(),
                    etab.get_value(),
                    &SignerLienBody {
                        defi_id,
                        code: code.get_untracked(),
                    },
                )
                .await?;
            donnees.refetch();
            Ok("Attestation signée. Merci.".to_string())
        });
    };
    let telecharger = move |_| {
        ecriture.lancer(async move {
            let octets = session::client_public()
                .stages_lien_attestation_pdf(&jeton.get_value(), etab.get_value())
                .await?;
            enregistrer_telechargement(FICHIER, "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Attestation téléchargée.".to_string())
        });
    };
    view! {
        {move || donnees.get().and_then(Result::ok).flatten().map(|a| {
            let a_signer = a.etat == "a_signer";
            let absences = if a.jours_absents.is_empty() {
                "Aucune absence.".to_string()
            } else {
                format!("Absences : {}.", jours_fr(&a.jours_absents))
            };
            view! {
                <section class="stg-groupe" aria-labelledby="stg-t-attestation">
                    <h2 id="stg-t-attestation">"Attestation de stage"</h2>
                    <p>{etat_badge(&a.etat)}</p>
                    <p>{format!("{} jours de présence sur {}. {absences}", a.jours_effectifs, a.jours_prevus)}</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Lire l'attestation"</Bouton>
                    {a_signer.then(|| view! {
                        <p class="texte-attenue">"Si un jour est faux, ne signez pas : prévenez le référent."</p>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Recevoir mon code de signature"</Bouton>
                        {move || defi.get().map(|_| view! {
                            <ChampTexte id="stg-t-code" libelle="Code reçu" valeur=code inputmode="numeric" autocomplete="one-time-code"/>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer)>"Signer l'attestation"</Bouton>
                        })}
                    })}
                </section>
            }
        })}
    }
}

// ───────────────────────── Élève et responsables ─────────────────────────

/// Sous les conventions : les attestations et, pour l'élève, l'évaluation de l'accueil.
#[component]
pub fn MesAttestations(ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().stages_mes_attestations().await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des attestations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let l: Vec<MonAttestationDto> = l
                    .into_iter()
                    .filter(|m| m.attestation.is_some() || m.peut_evaluer_accueil || m.accueil_evalue)
                    .collect();
                (!l.is_empty()).then(|| view! {
                    <h2>"Fin de stage"</h2>
                    <ul class="stg-liste">
                        {l.into_iter().map(|m| view! { <Mienne m=m liste=liste ecriture=ecriture/> }).collect_view()}
                    </ul>
                }).into_any()
            }
        }}
    }
}

#[component]
fn Mienne(
    m: MonAttestationDto,
    liste: LocalResource<Result<Vec<MonAttestationDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = m.stage_id;
    let telecharger = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().stages_attestation_pdf(id).await?;
            enregistrer_telechargement(FICHIER, "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Attestation téléchargée.".to_string())
        });
    };
    let motif = RwSignal::new(String::new());
    let jours = RwSignal::new(String::new());
    let contester = move |_| {
        let lus = lire_jours(&jours.get_untracked());
        ecriture.lancer(async move {
            let jours = lus.ok_or_else(|| {
                ent_web_api::ApiError::Invalide("Une date n'est pas lisible.".into())
            })?;
            session::client()
                .stages_contester_attestation(
                    id,
                    &ContesterAttestationBody {
                        jours,
                        motif: motif.get_untracked(),
                    },
                )
                .await?;
            liste.refetch();
            Ok("Votre contestation est partie.".to_string())
        });
    };
    view! {
        <li class="stg-carte">
            <strong>{m.eleve.clone()}</strong>{format!(" · {}", m.organisme)}
            {m.du.zip(m.au).map(|(d, a)| view! {
                <p class="texte-attenue">{format!("Du {} au {}", date_en_phrase(d), date_en_phrase(a))}</p>
            })}
            {m.attestation.clone().map(|a| view! {
                <p>{etat_badge(&a.etat)}" "{resume(&a)}</p>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Télécharger l'attestation"</Bouton>
                {if m.contestation_en_cours {
                    view! { <p class="texte-attenue">"Contestation en attente de réponse."</p> }.into_any()
                } else {
                    view! {
                        <details>
                            <summary>"Les jours sont faux ?"</summary>
                            <ChampTexte id=format!("stg-jours-{id}") libelle="Jours concernés (JJ/MM/AAAA)" valeur=jours/>
                            <ZoneTexte id=format!("stg-cont-{id}") libelle="Ce qui est inexact" valeur=motif/>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(contester)>"Contester"</Bouton>
                        </details>
                    }.into_any()
                }}
            })}
            {m.peut_evaluer_accueil.then(|| view! { <Accueil id=id liste=liste ecriture=ecriture/> })}
            {m.accueil_evalue.then(|| view! { <p class="texte-attenue">"Vous avez évalué l'accueil. Merci."</p> })}
        </li>
    }
}

/// L124-4 : quatre questions, sans effet sur l'évaluation de l'élève.
#[component]
fn Accueil(
    id: Uuid,
    liste: LocalResource<Result<Vec<MonAttestationDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let notes: [RwSignal<String>; 4] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let recommande = RwSignal::new(false);
    let commentaire = RwSignal::new(String::new());
    let envoyer = move |_| {
        let n = |i: usize| notes[i].get_untracked().parse::<u8>().unwrap_or(0);
        let b = AvisAccueilBody {
            accueil: n(0),
            encadrement: n(1),
            activites: n(2),
            securite: n(3),
            recommande: recommande.get_untracked(),
            commentaire: Some(commentaire.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().stages_avis_accueil_eleve(id, &b).await?;
            liste.refetch();
            Ok("Merci, votre avis est enregistré.".to_string())
        });
    };
    let questions = [
        "J'ai été bien accueilli",
        "J'ai été encadré et accompagné",
        "Les activités correspondaient à ce qui était prévu",
        "Je me suis senti en sécurité",
    ];
    view! {
        <details>
            <summary>"Évaluer l'accueil de l'organisme"</summary>
            <p class="texte-attenue">
                "Sans effet sur votre évaluation. L'organisme ne voit pas vos réponses."
            </p>
            {questions.iter().enumerate().map(|(i, q)| view! {
                <Selection id=format!("stg-acc-{id}-{i}") libelle=*q valeur=notes[i] options=vec![
                    (String::new(), "Choisir".to_string()),
                    ("1".to_string(), "Pas du tout".to_string()),
                    ("2".to_string(), "Plutôt non".to_string()),
                    ("3".to_string(), "Plutôt oui".to_string()),
                    ("4".to_string(), "Tout à fait".to_string()),
                ]/>
            }).collect_view()}
            <Case id=format!("stg-acc-{id}-reco") libelle="Je recommanderais ce lieu de stage" coche=recommande/>
            <ZoneTexte id=format!("stg-acc-{id}-com") libelle="Commentaire (facultatif)" valeur=commentaire/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer"</Bouton>
        </details>
    }
}

// ───────────────────────── Semaines par classe et accueil ─────────────────────────

#[component]
pub fn PageSemaines() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().stages_classes_semaines().await });
    let classe = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let tableau = LocalResource::new(move || {
        let _ = version.get();
        let c = classe.get();
        async move {
            if c.is_empty() {
                Ok(None)
            } else {
                session::client().stages_semaines(&c).await.map(Some)
            }
        }
    });
    let accueil =
        LocalResource::new(|| async { session::client().stages_accueil_organismes().await });
    view! {
        <Title text="Semaines de stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Semaines de stage".to_string()
            sous_titre="Semaines attestées par élève, à certifier avant l'examen.".to_string()
        />
        <div class="stg-actions">
            <LienBouton href="/web/stages/suivis" variante=Variante::Secondaire>"Retour au suivi"</LienBouton>
        </div>
        <RetourEcriture ecriture=ecriture/>
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Les classes ayant une période en entreprise apparaîtront ici."/>
            }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une classe".to_string())];
                options.extend(l.into_iter().map(|c| (c.classe.clone(), c.classe)));
                view! { <Selection id="stg-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
            }
        }}
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du décompte…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(t))) => view! { <Tableau t=t classe=classe.get_untracked() ecriture=ecriture/> }.into_any(),
        }}
        {move || accueil.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="stg-groupe" aria-labelledby="stg-h-accueil">
                <h2 id="stg-h-accueil">"Accueil vu par les élèves"</h2>
                <ul class="stg-liste">
                    {l.into_iter().map(|o| view! {
                        <li class="stg-carte">
                            <strong>{o.organisme}</strong>
                            <p>{format!(
                                "{} réponse(s). Accueil {}, encadrement {}, activités {}, sécurité {} (sur 4). {} le recommandent.",
                                o.reponses, semaines(o.accueil), semaines(o.encadrement), semaines(o.activites),
                                semaines(o.securite), o.recommandent
                            )}</p>
                            {o.commentaires.into_iter().map(|c| view! { <p class="texte-attenue">{c}</p> }).collect_view()}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Tableau(t: SemainesClasseDto, classe: String, ecriture: Ecriture) -> impl IntoView {
    let peut = t.peut_certifier;
    let dues = RwSignal::new(t.semaines_dues.map(|n| n.to_string()).unwrap_or_default());
    let classe = StoredValue::new(classe);
    let fixer = move |_| {
        let n = dues.get_untracked().trim().parse::<u16>().unwrap_or(0);
        ecriture.lancer(async move {
            session::client()
                .stages_fixer_semaines(&classe.get_value(), &SemainesDuesBody { semaines: n })
                .await?;
            Ok("Semaines dues enregistrées.".to_string())
        });
    };
    view! {
        {match t.semaines_dues {
            Some(n) => view! { <p>{format!("Semaines dues sur le cycle : {n}")}</p> }.into_any(),
            None => view! { <Alerte niveau=Niveau::Avertissement titre="Semaines dues non renseignées : les manques ne sont pas signalés."/> }.into_any(),
        }}
        {peut.then(|| view! {
            <ChampTexte id="stg-dues" libelle="Semaines dues" valeur=dues genre="number"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(fixer)>"Enregistrer"</Bouton>
        })}
        <ul class="stg-liste">
            {t.eleves.into_iter().map(|e| {
                let eleve = e.eleve_id;
                let certifier = move |_| {
                    ecriture.lancer(async move {
                        session::client().stages_certifier_semaines(eleve).await?;
                        Ok("Décompte certifié.".to_string())
                    });
                };
                let certification = match e.certifie_le {
                    Some(d) if e.certification_perimee => format!("Certifié le {}, à refaire.", date_en_phrase(d)),
                    Some(d) => format!("Certifié le {}.", date_en_phrase(d)),
                    None => "Non certifié.".to_string(),
                };
                view! {
                    <li class="stg-carte">
                        <strong>{e.eleve.clone()}</strong>" "
                        {(e.manquantes_dixiemes > 0).then(|| view! {
                            <Badge libelle=format!("Manque {} sem.", semaines(e.manquantes_dixiemes)) ton=TonEtat::Mal/>
                        })}
                        <p>{format!("{} semaines attestées ({} jours). {certification}", semaines(e.semaines_dixiemes), e.jours_effectifs)}</p>
                        {(e.attestations_manquantes > 0).then(|| view! {
                            <p class="texte-attenue">{format!("{} attestation(s) à obtenir.", e.attestations_manquantes)}</p>
                        })}
                        {(peut && e.jours_effectifs > 0).then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(certifier)>
                                "Certifier"
                            </Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_et_semaines() {
        assert_eq!(semaines(45), "4,5");
        assert_eq!(
            lire_jours("09/12/2098, 2098-12-10").map(|l| l.len()),
            Some(2)
        );
        assert_eq!(lire_jours(""), Some(Vec::new()));
        assert!(lire_jours("hier").is_none());
    }
}
