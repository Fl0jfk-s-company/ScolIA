//! `/web/signatures` (socle 7, lots D6 et D12) : mes documents à signer (clé d'accès ou code), le parapheur de la
//! direction, et pour qui gère les signatures : lancer, suivre, annuler. Le serveur décide de tout.

mod constat;
pub mod modele;

use ent_types::documents_coffre::FiltreRegistreDto;
use ent_types::documents_signature::{
    LancerCircuitDto, LigneASignerDto, SignerCodeDto, SignerPasskeyDto,
};
use ent_web_api::ApiError;
use ent_web_api::{lien_document_a_signer, lien_piece_circuit};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    avancement, en_ligne, libelle_etat_circuit, libelle_signataire, propose, se_reemet, se_signe,
};

#[component]
pub fn PageSignatures() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Signatures"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Signatures".to_string()
            sous_titre="Les documents à signer et le suivi des signatures.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) => {
                let d = droits.get();
                if d.personnel || d.portail_famille || d.mes_absences {
                    view! {
                        <ASigner parapheur=false/>
                        {d.personnel.then(|| view! { <ASigner parapheur=true/> })}
                        {move || moteur.get().a("documents.signatures.gerer").then(|| view! { <Suivi/> })}
                    }.into_any()
                } else {
                    view! { <AccesRefuse message="Cette page est réservée aux familles, aux élèves et au personnel."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn ASigner(parapheur: bool) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            if parapheur {
                session::client().signatures_parapheur().await
            } else {
                session::client().signatures_a_signer().await
            }
        }
    });
    let (titre, vide, id) = if parapheur {
        (
            "Parapheur de l'établissement",
            "Rien n'attend votre signature pour l'établissement.",
            "sg-parapheur",
        )
    } else {
        (
            "Mes documents à signer",
            "Aucun document n'attend votre signature.",
            "sg-mes",
        )
    };
    view! {
        <section aria-labelledby=id>
            <h2 id=id class="vs-section-titre">{titre}</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signer" message=vide/> }.into_any(),
                Some(Ok(l)) => {
                    let a_la_suite: Vec<Uuid> = l.iter().filter(|x| parapheur && propose(x, "passkey")).map(|x| x.signataire_id).collect();
                    view! {
                        {(a_la_suite.len() > 1).then(|| view! { <ALaSuite ids=a_la_suite ecriture=ecriture/> })}
                        <ul class="ui-liste">
                            {l.into_iter().map(|x| view! { <Ligne l=x ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

/// Le parapheur chargé : les signatures s'enchaînent, avec une confirmation par la clé d'accès pour **chaque** document
/// (la preuve reste propre à chacun). La première erreur arrête la série.
#[component]
fn ALaSuite(ids: Vec<Uuid>, ecriture: Ecriture) -> impl IntoView {
    let nombre = ids.len();
    let signer = move |_| {
        let ids = ids.clone();
        ecriture.lancer(async move {
            let mut faits = 0usize;
            for id in ids {
                let suite: Result<(), ent_web_api::ApiError> = async {
                    let defi = session::client().signature_defi_passkey(id).await?;
                    let credential = crate::noyau::webauthn::signer_defi(&defi.options)
                        .await
                        .map_err(|e| ent_web_api::ApiError::Invalide(e.to_string()))?;
                    session::client()
                        .signature_passkey(&SignerPasskeyDto {
                            defi_id: defi.defi_id,
                            credential,
                        })
                        .await?;
                    Ok(())
                }
                .await;
                match suite {
                    Ok(()) => faits += 1,
                    // Des signatures sont déjà posées : la liste se recharge et ne les propose plus.
                    Err(e) if faits > 0 => {
                        return Ok(format!(
                            "{faits} document(s) signé(s), puis arrêt : {}",
                            crate::noyau::ecriture::message_echec(e)
                        ))
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(format!("{faits} document(s) signé(s)."))
        });
    };
    view! {
        <p>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer)>{format!("Signer les {nombre} à la suite")}</Bouton>
            " "<span class="texte-attenue">"Relisez chaque document avant : votre clé d'accès vous est demandée pour chacun."</span>
        </p>
    }
}

#[component]
fn Ligne(l: LigneASignerDto, ecriture: Ecriture) -> impl IntoView {
    let id = l.signataire_id;
    let defi_code = RwSignal::new(None::<(Uuid, String)>);
    let code = RwSignal::new(String::new());
    let refus = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let par_passkey = propose(&l, "passkey");
    let par_code = propose(&l, "code_sms");
    let ailleurs = !en_ligne(&l);
    let echeance = l
        .echeance
        .map(|d| format!("À signer avant le {}", d.format("%d/%m/%Y")));
    let signer_passkey = move |_| {
        ecriture.lancer(async move {
            let defi = session::client().signature_defi_passkey(id).await?;
            let credential = crate::noyau::webauthn::signer_defi(&defi.options)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            let f = session::client()
                .signature_passkey(&SignerPasskeyDto {
                    defi_id: defi.defi_id,
                    credential,
                })
                .await?;
            Ok(f.avertissement
                .unwrap_or_else(|| "Document signé.".to_string()))
        });
    };
    let envoyer_code = move |_| {
        ecriture.lancer(async move {
            let d = session::client().signature_envoyer_code(id).await?;
            let phrase = format!("Un code vient d'être envoyé à {}.", d.canal_masque);
            defi_code.set(Some((d.defi_id, d.canal_masque)));
            Ok(phrase)
        });
    };
    let signer_code = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((defi_id, _)) = defi_code.get_untracked() else {
            return;
        };
        let saisi = code.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            let f = session::client()
                .signature_code(
                    id,
                    &SignerCodeDto {
                        defi_id,
                        code: saisi,
                    },
                )
                .await?;
            Ok(f.avertissement
                .unwrap_or_else(|| "Document signé.".to_string()))
        });
    };
    let refuser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client().signature_refuser(id, &m).await?;
            Ok("Refus enregistré : l'établissement en est informé.".to_string())
        });
    };
    let champ_code = format!("sg-code-{id}");
    let champ_motif = format!("sg-motif-{id}");
    let formule = l.formule_delegation.clone();
    let accessible = format!("Lire le document : {} (téléchargement)", l.titre);
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{l.titre.clone()}</span>
                {echeance.map(|e| view! { <span class="texte-attenue">{e}</span> })}
                {formule.map(|f| view! { <span class="texte-attenue">{f}</span> })}
                {ailleurs.then(|| view! { <span class="texte-attenue">"Cette signature se fait au secrétariat ou sur papier."</span> })}
                {move || defi_code.get().map(|_| {
                    let champ = champ_code.clone();
                    view! {
                        <form class="ra-formulaire" on:submit=signer_code novalidate>
                            <ChampTexte id=champ libelle="Code reçu" valeur=code inputmode="numeric" autocomplete="one-time-code"/>
                            <Bouton soumettre=true en_cours=ecriture.en_cours>"Valider le code"</Bouton>
                        </form>
                    }
                })}
                {move || refus.get().then(|| {
                    let champ = champ_motif.clone();
                    view! {
                        <form class="ra-formulaire" on:submit=refuser novalidate>
                            <ChampTexte id=champ libelle="Pourquoi refusez-vous de signer ?" valeur=motif requis=true/>
                            <Bouton soumettre=true en_cours=ecriture.en_cours>"Confirmer le refus"</Bouton>
                        </form>
                    }
                })}
            </div>
            <a class="ui-btn ui-btn--secondaire" href=lien_document_a_signer(id) aria-label=accessible>"Lire"</a>
            {par_passkey.then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer_passkey)>"Signer avec ma clé d'accès"</Bouton>
            })}
            {par_code.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer_code)>"Recevoir un code"</Bouton>
            })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| refus.update(|r| *r = !*r))>"Refuser"</Bouton>
        </li>
    }
}

#[component]
fn Suivi() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let documents = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .coffre_registre(&FiltreRegistreDto {
                    etat: Some("emis".to_string()),
                    limite: Some(100),
                    ..FiltreRegistreDto::default()
                })
                .await
        }
    });
    let choisi = RwSignal::new(None::<Uuid>);
    view! {
        <section aria-labelledby="sg-suivi">
            <h2 id="sg-suivi" class="vs-section-titre">"Faire signer et suivre"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match documents.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des documents…"/> }.into_any(),
                // Qui gère des signatures sans lire le registre : pas de cadre « Accès refusé », rien.
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| documents.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let gestes = moteur.get().a("documents.emettre");
                    let l: Vec<_> = l.into_iter().filter(|d| se_signe(&d.nature_code) || se_reemet(&d.nature_code)).collect();
                    if l.is_empty() {
                        view! { <EtatVide titre="Aucun document" message="Aucun document à faire signer ou à corriger pour l'instant."/> }.into_any()
                    } else {
                        view! {
                            <ul class="ui-liste">
                                {l.into_iter().map(|d| {
                                    let id = d.document_id;
                                    let meta = format!("{} — {}", d.numero_affiche.clone().unwrap_or_default(), d.cree_le.format("%d/%m/%Y"));
                                    let accessible = format!("Ouvrir les gestes du document : {}", d.titre);
                                    let nature = d.nature_code.clone();
                                    let detail = StoredValue::new((nature, gestes));
                                    view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal">
                                                <span class="ui-liste__titre">{d.titre}</span>
                                                <span class="texte-attenue">{meta}</span>
                                                {move || (choisi.get() == Some(id)).then(|| {
                                                    let (nature, gestes) = detail.get_value();
                                                    view! { <Gestes document=id nature=nature gestes=gestes ecriture=ecriture version=version/> }
                                                })}
                                            </div>
                                            <Bouton variante=Variante::Secondaire libelle_accessible=accessible
                                                on_click=Callback::new(move |_| {
                                                    choisi.update(|c| *c = if *c == Some(id) { None } else { Some(id) });
                                                })>"Gérer"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}

/// Les circuits d'un document, le lancement d'une signature, l'annulation et la correction.
#[component]
fn Gestes(
    document: Uuid,
    nature: String,
    gestes: bool,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let signable = se_signe(&nature);
    let reemettable = se_reemet(&nature);
    let circuits = LocalResource::new(move || {
        let _ = version.get();
        async move {
            if signable {
                session::client().circuits_du_document(document).await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let agents = LocalResource::new(move || async move {
        if signable {
            session::client().signatures_agents().await
        } else {
            Ok(Vec::new())
        }
    });
    let titulaires = RwSignal::new(true);
    let agent = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let annuler_ouvert = RwSignal::new(false);
    // Motif propre à l'annulation d'une demande de signature : celui du dialogue n'est saisi que dialogue ouvert.
    let motif_demande = RwSignal::new(String::new());
    let lancer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let d = LancerCircuitDto {
            titulaires: titulaires.get_untracked(),
            agents_etablissement: Uuid::parse_str(&agent.get_untracked())
                .into_iter()
                .collect(),
            echeance: chrono::NaiveDate::parse_from_str(
                echeance.get_untracked().trim(),
                "%Y-%m-%d",
            )
            .ok(),
            sequentiel: false,
        };
        ecriture.lancer(async move {
            let r = session::client().circuit_lancer(document, &d).await?;
            Ok(format!(
                "Signature demandée à {} personne(s).",
                r.signataires
            ))
        });
    };
    let corriger = move |annuler: bool| {
        let m = motif.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            if annuler {
                session::client().document_annuler(document, &m).await?;
                Ok("Document annulé.".to_string())
            } else {
                session::client().document_reemettre(document, &m).await?;
                Ok("Nouvelle version émise au même numéro.".to_string())
            }
        });
    };
    view! {
        {signable.then(|| view! {
            {move || match circuits.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| circuits.refetch())/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| {
                    let (etat, ton) = libelle_etat_circuit(&c.etat);
                    let cid = c.id;
                    let ouvert = c.etat == "ouvert";
                    let lignes = c.signataires.clone();
                    view! {
                        <div>
                            <Badge libelle=etat ton=ton/>" "<span class="texte-attenue">{avancement(&c)}</span>
                            <ul>{lignes.into_iter().map(|s| view! {
                                <li>
                                    {libelle_signataire(&s)}
                                    {ouvert.then(|| view! { <constat::Constat signataire=s ecriture=ecriture/> })}
                                </li>
                            }).collect_view()}</ul>
                            {c.pdf_signe.then(|| view! { <a class="ui-btn ui-btn--secondaire" href=lien_piece_circuit(cid, "signe")>"PDF signé"</a> })}
                            {c.preuve.then(|| view! { <a class="ui-btn ui-btn--secondaire" href=lien_piece_circuit(cid, "preuve")>"Dossier de preuve"</a> })}
                            {ouvert.then(|| view! { <constat::Prolonger circuit=cid ecriture=ecriture/> })}
                            {ouvert.then(|| view! {
                                <ChampTexte id=format!("sg-mc-{cid}") libelle="Motif de l'annulation de la demande" valeur=motif_demande/>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let m = motif_demande.get_untracked().trim().to_string();
                                    ecriture.lancer(async move {
                                        session::client().circuit_annuler(cid, &m).await?;
                                        Ok("Demande de signature annulée.".to_string())
                                    });
                                })>"Annuler la demande de signature"</Bouton>
                            })}
                        </div>
                    }
                }).collect_view().into_any(),
            }}
            <form class="ra-formulaire" on:submit=lancer novalidate>
                <Case id=format!("sg-tit-{document}") libelle="Les responsables de l'élève (ou l'élève majeur)" coche=titulaires/>
                {move || match agents.get() {
                    Some(Ok(a)) if !a.is_empty() => {
                        let mut o = vec![(String::new(), "Personne".to_string())];
                        o.extend(a.into_iter().map(|x| (x.agent_id.to_string(), x.nom)));
                        view! { <Selection id=format!("sg-ag-{document}") libelle="Signe pour l'établissement" valeur=agent options=o/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <ChampTexte id=format!("sg-ech-{document}") libelle="Date limite (facultative)" valeur=echeance genre="date"/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Demander la signature"</Bouton>
            </form>
        })}
        {gestes.then(|| view! {
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annuler_ouvert.set(true))>"Corriger ou annuler"</Bouton>
            <Dialogue ouvert=annuler_ouvert titre="Corriger ou annuler le document" id=format!("sg-dlg-{document}")>
                <ChampTexte id=format!("sg-mot-{document}") libelle="Motif (conservé au journal)" valeur=motif requis=true/>
                <div class="ra-actions">
                    {reemettable.then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| corriger(false))>"Émettre une version corrigée"</Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| corriger(true))>"Annuler le document"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| annuler_ouvert.set(false))>"Fermer"</Bouton>
                </div>
            </Dialogue>
        })}
    }
}
